// SPDX-License-Identifier: LGPL-2.1-or-later
//! B164, B165, B166, B172, B120 e B177: do documento até a peça que vai para a impressora.

use fenkra_conversor::impressao::{gravar_3mf, planejar, planejar_com, OpcoesImpressao, PlanoImpressao};
use fenkra_conversor::impressao_corpo::{gravar_cupom, gravar_vigas, tem_vigas, CORTE_FORA};
use fenkra_core::preparo_impressao::*;
use fenkra_core::{BoolOp, Document, FeatureKind, MeshImport, OriginPlane, PlaneRef, PrimKind, Primitive};
use fenkra_malha::analise::{Nivel, Tipo};
use fenkra_malha::{Andamento, Malha};
use fenkra_solidos::corpo_malha::embutir;
use std::collections::HashMap;

/// Bloco com um canto na origem, como corpo de malha: não precisa do kernel.
fn bloco(l: [f64; 3], p: PreparoImpressao) -> Document {
    let mut m = fenkra_malha::cena::cubo("Bloco", 1.);
    let a = m.caixa().unwrap().0;
    m.pos.iter_mut().for_each(|q| *q = [0, 1, 2].map(|i| (q[i] - a[i]) * l[i]));
    let mut d = Document::new("Bloco");
    let dados = embutir(&mut d, &m);
    d.add_feature(FeatureKind::MeshImport(MeshImport { path: "x.stl".into(), solid: false, corpo: true, dados }));
    d.impressao = Some(p);
    d
}

fn plano(d: &Document) -> PlanoImpressao {
    planejar(d, &OpcoesImpressao::default(), &HashMap::new()).unwrap()
}

fn medida(m: &Malha) -> [f64; 3] {
    let (a, b) = m.caixa().unwrap();
    [0, 1, 2].map(|i| b[i] - a[i])
}

#[test]
fn receita_vazia_deixa_a_peca_como_no_projeto() {
    let p = plano(&bloco([40., 30., 20.], PreparoImpressao::default()));
    assert!(p.pronto() && p.corpos[0].derivado.is_none());
    assert_eq!(p.corpos[0].analise.nivel(), Nivel::Bom);
}

/// 100 x 50 x 20 com 2 % em X: 102,0408 mm. O documento não muda.
#[test]
fn contracao_sai_na_peca_e_nao_no_documento() {
    let d = bloco([100., 50., 20.], PreparoImpressao { contracao: [2., 0., 0.], ..Default::default() });
    let antes = d.clone();
    let p = plano(&d);
    let m = medida(&p.corpos[0].unida);
    assert!((m[0] - 102.040816).abs() < 1e-5 && (m[1] - 50.).abs() < 1e-9 && (m[2] - 20.).abs() < 1e-9, "{m:?}");
    assert!(d == antes && p.corpos[0].derivado.is_some());
}

/// Barra de 300 numa mesa de 220: inteira não cabe; cortada no meio dá duas partes de 150 e dois pinos.
#[test]
fn barra_grande_dividida_cabe_e_traz_os_pinos() {
    let inteira = plano(&bloco([300., 30., 20.], PreparoImpressao::default()));
    assert_eq!(inteira.corpos[0].analise.item(Tipo::Cabe).unwrap().nivel, Nivel::Ruim);
    let corte = CorteImp { normal: [1., 0., 0.], posicao: 150. };
    let p = plano(&bloco([300., 30., 20.], PreparoImpressao { cortes: vec![corte], ..Default::default() }));
    assert_eq!(p.corpos.len(), 4, "{:?}", p.corpos.iter().map(|c| &c.nome).collect::<Vec<_>>());
    assert!(p.corpos.iter().all(|c| c.coube));
    assert_eq!(p.corpos.iter().filter(|c| c.derivado.as_ref().unwrap().pino).count(), 2);
    // o material das partes é o da barra menos os quatro furos: cada furo tem 6,3 de diâmetro e 8,15 de fundo
    let v: f64 = p.corpos[..2].iter().map(|c| c.unida.volume()).sum();
    let furo = fenkra_malha::cilindros::area_do_poligono(3.15, 48) * 8.15;
    assert!((v - (180_000. - 4. * furo)).abs() < 0.01, "{v}");
    // cada parte fica em pé na face de corte
    let z = fenkra_malha::impressao::medida_depois(&p.corpos[0].posicao, &p.corpos[0].unida)[2];
    assert!((z - 150.).abs() < 1e-6);
}

#[test]
fn corte_que_nao_passa_pela_peca_avisa() {
    let p = plano(&bloco([40., 30., 20.], PreparoImpressao { cortes: vec![CorteImp { normal: [0., 0., 1.], posicao: 90. }], ..Default::default() }));
    assert!(p.corpos.len() == 1 && p.corpos[0].derivado.as_ref().unwrap().avisos.contains(&CORTE_FORA));
}

/// Cubo de 20 com casca de 1 e vigas a 20 %: 8000 - 18³·0,8 = 3334 mm³, com folga para a célula cortada.
#[test]
fn trelica_grava_malha_e_vigas() {
    let miolo = MioloImp { celula: CelulaImp::CorpoCentrado, tamanho: 10., cheio: 20., casca: 1. };
    let p = plano(&bloco([20.; 3], PreparoImpressao { miolo: Some(miolo), ..Default::default() }));
    let m = p.corpos[0].derivado.as_ref().unwrap().miolo.as_ref().unwrap();
    assert!((m.leve - 3334.).abs() < 300., "{}", m.leve);
    assert!(tem_vigas(&p));
    let pasta = std::env::temp_dir().join(format!("fenkra_vigas_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let (a, b, c) = (pasta.join("vigas.3mf"), pasta.join("malha.3mf"), pasta.join("cupom.stl"));
    gravar_vigas(&p, "Cubo", &a).unwrap();
    gravar_3mf(&p, &OpcoesImpressao::default(), "Cubo", &b).unwrap();
    gravar_cupom(&c).unwrap();
    let lido = fenkra_malha::ler_arquivo(&c).unwrap();
    assert!((fenkra_malha::juntar(lido.no_lugar().iter()).soldada().volume() - 14000.).abs() < 0.1);
    assert!(std::fs::metadata(&a).unwrap().len() < std::fs::metadata(&b).unwrap().len(), "a treliça é bem menor que os triângulos");
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn cancelar_para_a_conta_com_a_mensagem_certa() {
    let a = Andamento::default();
    a.cancelar();
    let e = planejar_com(&bloco([20.; 3], PreparoImpressao::default()), &OpcoesImpressao::default(), &HashMap::new(), &a).unwrap_err();
    assert!(e.to_string().contains(fenkra_malha::andamento::CANCELADO), "{e}");
}

/// Tubo de 40 por fora, 10 por dentro e 40 de comprimento, deitado: a gota tira (1 - π/4)·5²·40 = 214,6 mm³.
#[test]
fn gota_no_furo_de_um_solido_deitado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("Tubo");
    for (raio, altura, op) in [("20", "40", BoolOp::Add), ("5", "50", BoolOp::Cut)] {
        d.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Cilindro, plane: PlaneRef::Origin(OriginPlane::XY), a: raio.into(), b: altura.into(), c: "0".into(), d: "0".into(), op }));
    }
    let o = OpcoesImpressao { desvio: 0.001, angulo: 3., ..Default::default() };
    let deitado = HashMap::from([(d.collectors[0].id, [1., 0., 0.])]);
    let sem = planejar(&d, &o, &deitado).unwrap();
    d.impressao = Some(PreparoImpressao { gota: true, ..Default::default() });
    let com = planejar(&d, &o, &deitado).unwrap();
    let tirado = sem.corpos[0].unida.volume() - com.corpos[0].unida.volume();
    assert!((tirado - 214.6).abs() < 4., "{tirado}");
    let (a, b) = (medida(&sem.corpos[0].unida), medida(&com.corpos[0].unida));
    assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-6), "{a:?} {b:?}");
    let f = &com.corpos[0].derivado.as_ref().unwrap().furos;
    assert!(f.len() == 1 && f[0].gota && (f[0].antes - 10.).abs() < 0.01, "{f:?}");
    // em pé o furo não precisa de gota
    assert!(planejar(&d, &o, &HashMap::new()).unwrap().corpos[0].derivado.as_ref().unwrap().furos.is_empty());
}
