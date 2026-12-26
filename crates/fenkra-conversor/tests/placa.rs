// SPDX-License-Identifier: LGPL-2.1-or-later
//! B142: placa eletrônica em IDF e IDX vira chapa editável com furos e componentes em bloco.

use fenkra_conversor::{Destino, Formato, Importado, OpcoesImportar, Registro, UnidadeArquivo, NOTAS};
use fenkra_core::{Document, FeatureKind};
use fenkra_solidos::{recompute, Status};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

fn pasta(teste: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("Fenkra placa açaí {} {teste}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// 80 x 50 x 2 mm, com um recorte quadrado de 10 mm, um furo de 6 mm, um encostado na borda e uma via.
const PLACA: &str = ".HEADER
BOARD_FILE 3.0 \"teste\" 2026/12/25 1
Controle MM
.END_HEADER
.BOARD_OUTLINE MCAD
2.0
0 0 0 0
0 80 0 0
0 80 50 0
0 0 50 0
0 0 0 0
1 60 30 0
1 70 30 0
1 70 40 0
1 60 40 0
1 60 30 0
.END_BOARD_OUTLINE
.DRILLED_HOLES
6 10 10 NPTH BOARD MTG ECAD
6 1 25 NPTH BOARD MTG ECAD
0.3 40 25 PTH BOARD VIA ECAD
.END_DRILLED_HOLES
.PLACEMENT
\"CI 8\" X U1
30 20 0.5 90 TOP PLACED
\"CI 8\" X U2
30 20 0 0 BOTTOM PLACED
FALTA Y R1
5 5 0 0 TOP PLACED
.END_PLACEMENT
";

/// 12 x 6 x 3 mm, com a origem no canto.
const BIBLIOTECA: &str = ".HEADER
LIBRARY_FILE 3.0 \"teste\" 2026/12/25 1
.END_HEADER
.ELECTRICAL
\"CI 8\" X MM 3
0 0 0 0
0 12 0 0
0 12 6 0
0 0 6 0
0 0 0 0
.END_ELECTRICAL
";

/// Chapa: 80 x 50, menos o recorte de 10 x 10, menos o furo de raio 3, vezes a espessura de 2.
fn volume_da_placa() -> f64 {
    (80. * 50. - 100. - PI * 9.) * 2.
}
const VOLUME_DO_CI: f64 = 12. * 6. * 3.;

fn gravar(dir: &Path, com_biblioteca: bool) -> PathBuf {
    let a = dir.join("controle.emn");
    std::fs::write(&a, PLACA).unwrap();
    if com_biblioteca {
        std::fs::write(a.with_extension("emp"), BIBLIOTECA).unwrap();
    }
    a
}

fn ler(a: &Path, destino: Destino) -> Importado {
    Registro::default().importar(a, &OpcoesImportar { destino, ..Default::default() }).unwrap()
}

fn volume(d: &Document) -> f64 {
    let r = recompute(d);
    assert!(!r.status.values().any(|s| matches!(s, Status::Error(_))), "{:?}", r.status);
    r.bodies.iter().map(|b| b.mass.volume).sum()
}

#[test]
fn placa_e_componentes_viram_pecas_no_lugar() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let i = ler(&gravar(&pasta("conjunto"), true), Destino::Montagem);
    let r = &i.relatorio;
    assert_eq!((r.formato.as_str(), r.unidades.as_str()), ("IDF", "MM"));
    assert!((r.volume - volume_da_placa() - 2. * VOLUME_DO_CI).abs() < 1e-3, "{}", r.volume);
    // em cima: 2 da placa, 0,5 de afastamento e 3 do componente; embaixo: 3
    let (a, b) = r.caixa.unwrap();
    for (x, y) in [(a[0], 0.), (a[1], 0.), (a[2], -3.), (b[0], 80.), (b[1], 50.), (b[2], 5.5)] {
        assert!((x - y).abs() < 1e-3, "{a:?} {b:?}");
    }
    let c = i.conjunto.as_ref().unwrap();
    assert_eq!(c.pecas.len(), 2, "o componente repetido é uma peça só");
    let nomes: Vec<&str> = c.montagem.as_ref().unwrap().nodes.iter().map(|n| n.name.as_str()).collect();
    assert!(nomes.contains(&"U1") && nomes.contains(&"U2"), "{nomes:?}");
    // o componente de baixo é girado, não espelhado
    let u2 = c.montagem.as_ref().unwrap().nodes.iter().find(|n| n.name == "U2").unwrap();
    assert_eq!(u2.placement.rot[2], [0., 0., -1.]);
    assert_eq!(u2.placement.origin, [30., 20., 0.]);
    assert!((volume(&c.pecas[0].1) - volume_da_placa()).abs() < 1e-3);
}

#[test]
fn espessura_da_placa_e_um_parametro_e_o_documento_vai_e_volta_no_arquivo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let i = ler(&gravar(&pasta("uma"), true), Destino::UmaPeca);
    assert_eq!(i.relatorio.corpos, 3);
    assert!(matches!(i.doc.features[0].kind, FeatureKind::Sketch(_)));
    let mut d = Document::from_json(&i.doc.to_json()).unwrap();
    assert!((volume(&d) - volume_da_placa() - 2. * VOLUME_DO_CI).abs() < 1e-3);
    d.params.iter_mut().find(|p| p.name == "espessura").unwrap().expr = "1".into();
    assert!((volume(&d) - volume_da_placa() / 2. - 2. * VOLUME_DO_CI).abs() < 1e-3, "metade da espessura, metade da chapa");
}

#[test]
fn sem_biblioteca_a_placa_entra_e_o_relatorio_conta_o_que_faltou() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let i = ler(&gravar(&pasta("sem"), false), Destino::Montagem);
    assert!(i.conjunto.is_none());
    assert!((volume(&i.doc) - volume_da_placa()).abs() < 1e-3);
    let fora: Vec<(&str, &str)> = i.relatorio.nao_carrega.iter().filter(|n| n.args.len() == 2).map(|n| (n.args[0].as_str(), n.args[1].as_str())).collect();
    for esperado in [("componente sem medidas na biblioteca", "3"), ("furo de via", "1"), ("furo fora da placa, repetido ou encostado em outro contorno", "1")] {
        assert!(fora.contains(&esperado), "{fora:?}");
    }
    assert!(i.relatorio.nao_carrega.iter().all(|n| NOTAS.contains(&n.modelo.as_str())));
}

#[test]
fn unidade_corrigida_pela_pessoa_vale_para_a_chapa_editavel() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let a = gravar(&pasta("unidade"), true);
    let o = OpcoesImportar { destino: Destino::UmaPeca, unidade: UnidadeArquivo::Polegada, ..Default::default() };
    let i = Registro::default().importar(&a, &o).unwrap();
    let k = 25.4f64.powi(3);
    assert!((volume(&i.doc) / ((volume_da_placa() + 2. * VOLUME_DO_CI) * k) - 1.).abs() < 1e-6);
}

#[test]
fn idx_avisa_que_e_experimental() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("idx");
    // a sonda deixa a placa de prova na pasta
    let c = Registro::default().sondar(Formato::Idx, &dir).unwrap();
    assert!(c.ler && c.exata && c.montagem && c.unidade && !c.gravar);
    let i = ler(&dir.join("placa.idx"), Destino::Montagem);
    // 100 x 60 x 1,6 com furo de raio 2, e dois blocos de 20 x 10 x 5
    let esperado = (6000. - PI * 4.) * 1.6 + 2000.;
    assert!((i.relatorio.volume - esperado).abs() < 1e-3, "{}", i.relatorio.volume);
    assert!(i.relatorio.avisos.iter().any(|a| a.modelo.starts_with("Experimental")));
}

#[test]
fn arquivo_cortado_da_mensagem_e_placa_nao_se_grava() {
    let dir = pasta("cortado");
    let a = gravar(&dir, true);
    for n in (0..PLACA.len() - 20).step_by(7) {
        std::fs::write(&a, &PLACA[..n]).unwrap();
        assert!(Registro::default().importar(&a, &OpcoesImportar::default()).is_err() || !fenkra_kernel::AVAILABLE || PLACA[..n].contains(".END_BOARD_OUTLINE"), "{n}");
    }
    std::fs::write(&a, PLACA).unwrap();
    std::fs::write(a.with_extension("emp"), &BIBLIOTECA[..BIBLIOTECA.len() - 20]).unwrap();
    let e = Registro::default().importar(&a, &OpcoesImportar::default()).err().unwrap();
    assert!(e.to_string().contains("não termina"), "{e}");
    assert!(!Registro::default().formatos_de_gravacao().contains(&Formato::Idf));
}
