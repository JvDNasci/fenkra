// SPDX-License-Identifier: LGPL-2.1-or-later
//! Do perfil ao arquivo, com volume e tempo conferidos à mão.

use super::*;
use fenkra_core::cam::EixoFerramenta;
use fenkra_core::torno::{PalavraRosca, TipoTorno};
use std::f64::consts::PI;

/// Peça de revolução no eixo Z do modelo, com a ponta livre no maior z, que é o comprimento.
fn malha(perfil: &[[f64; 2]]) -> MalhaPeca {
    let l = -perfil[0][0];
    MalhaPeca { tris: revolver(perfil, 72).iter().map(|t| t.map(|p| [p[0], p[1], p[2] + l])).collect(), desvio: 0.01 }
}

fn situacao(ops: Vec<OpTorno>) -> SituacaoTorno {
    SituacaoTorno { nome: "Eixo".into(), torno: Torno { operacoes: ops, ..Default::default() }, centro: Ok([0.; 3]), impressao: "p".into(), alvos: HashMap::new() }
}

fn roda(s: &SituacaoTorno, m: &MalhaPeca) -> ProgramaTorno {
    calcular(s, m, &|| false).expect("não foi cancelado").expect("a peça tem eixo")
}

fn graves(p: &ProgramaTorno) -> Vec<String> {
    p.graves().map(|x| x.mensagem(|t| t)).collect()
}

/// Eixo de 60: Ø16 × 21, alívio Ø12 × 4 e Ø30 × 35.
const EIXO: [[f64; 2]; 8] = [[-60., 0.], [-60., 15.], [-25., 15.], [-25., 6.], [-21., 6.], [-21., 8.], [0., 8.], [0., 0.]];

fn completo() -> SituacaoTorno {
    let mut ops: Vec<OpTorno> = TipoTorno::TODOS.into_iter().enumerate().map(|(i, k)| OpTorno::nova(i as u32 + 1, k.rotulo(), k, i as u32 + 1)).collect();
    ops[4].passo = 2.;
    let mut s = situacao(ops);
    s.alvos.insert(5, Ok(AlvoGeo::Cilindro { a: [0., 0., 39.], b: [0., 0., 60.], raio: 8., interno: false }));
    s
}

#[test]
fn desbaste_de_cilindro_tem_o_volume_e_o_tempo_da_conta() {
    // peça Ø40 × 50, barra Ø44 sem sobra na ponta; passes de 1 mm no raio: 22 → 21 → 20
    let mut o = OpTorno::nova(1, "Desbaste 1", TipoTorno::Desbaste, 1);
    (o.sobremetal, o.passe, o.rpm, o.avanco) = (0., 1., 500., 0.2);
    let mut s = situacao(vec![o]);
    (s.torno.bruto, s.torno.sobra_face) = (Some(44.), 0.);
    let p = roda(&s, &malha(&[[-50., 0.], [-50., 20.], [0., 20.], [0., 0.]]));
    assert_eq!(graves(&p), Vec::<String>::new());
    assert_eq!(p.montado.limite, -52.);
    // anel π·(22² − 20²)·52 = 13722,5; o canto da ponta 0,8 na parede deixa 0,2146·0,8²·2π·20,2 ≈ 17
    assert!((p.removido - (PI * 84. * 52. - 17.)).abs() < 10., "{}", p.removido);
    // corte a 0,2 × 500 = 100 mm/min: dois passes de 54 e os recuos de 0,71; o contorno faz 2 + 1 + 1,26
    // (arco) + 51,2 + 3 = 58,5. Total 167,9 mm = 100,7 s. Rápidos: 22 mm no raio e 306 no eixo ≈ 4,4 s
    assert!((p.tempo - 105.1).abs() < 0.3, "{}", p.tempo);
    assert!((p.tempo_da_op[0].1 - p.tempo).abs() < 1e-9);
    assert_eq!(p.comparacao.invasao, 0.);
    assert!(p.comparacao.sobra_max < 0.02, "{:?}", p.comparacao);
}

#[test]
fn facear_tira_o_disco_da_ponta() {
    // barra Ø42, 1 mm de sobra em dois passes de 0,5: disco π·21²·1 = 1385,4
    let mut s = situacao(vec![OpTorno::nova(1, "Facear 1", TipoTorno::Facear, 1)]);
    s.torno.operacoes[0].rpm = 1000.;
    let p = roda(&s, &malha(&[[-50., 0.], [-50., 20.], [0., 20.], [0., 0.]]));
    assert_eq!(graves(&p), Vec::<String>::new());
    assert!((p.removido - PI * 441.).abs() < 1., "{}", p.removido);
    assert!(p.problemas.iter().any(|x| x.codigo == Codigo::SobraMaterial), "o diâmetro ficou por fazer");
}

#[test]
fn eixo_completo_sai_na_medida() {
    let p = roda(&completo(), &malha(&EIXO));
    assert_eq!(graves(&p), Vec::<String>::new());
    assert_eq!(p.comparacao.invasao, 0.);
    // só o canto do alívio, onde a ponta de 0,4 não entra
    assert!(p.comparacao.sobra_max < 0.45, "{:?}", p.comparacao);
    assert!(p.comparacao.sobra < 20., "{:?}", p.comparacao);
    // barra π·16²·91 menos o que fica: Ø32 × 28 na castanha, Ø30 × 37, Ø12 × 4 e Ø16 × 21 → π·6315 = 19839;
    // rosca: 10,5 sulcos de 2π/√3·(8·1,227² − 1,227³/3) = 41,5 → 435
    assert!((p.removido - (PI * 6315. + 435.)).abs() < 100., "{}", p.removido);
    // o arquivo tem as cinco operações, X em diâmetro e a rosca presa ao fuso
    let g = exportar(&p, &assinatura(&completo())).unwrap();
    for t in ["G21 G18", "T1 M6", "T5 M6", "G33 Z-21 K2", "SIMULE NA MAQUINA", "X EM DIAMETRO"] {
        assert!(g.contains(t), "falta {t} em:\n{g}");
    }
    assert!(g.is_ascii());
    // a barra no fim da reprodução é a mesma da conferência
    assert!((p.simulacao.barra(f64::MAX).volume() - p.resto.volume()).abs() < 1e-6);
    assert!((p.simulacao.barra(0.).volume() - PI * 256. * 91.).abs() < 1e-6);
}

#[test]
fn eixo_deitado_da_o_mesmo_arquivo() {
    let a = roda(&completo(), &malha(&EIXO));
    // o eixo Z da peça vira o X do modelo, fora da origem
    let leva = |p: P3| [p[2] + 5., p[0] + 100., p[1] - 7.];
    let m = malha(&EIXO);
    let m = MalhaPeca { tris: m.tris.iter().map(|t| t.map(leva)).collect(), ..m };
    let mut s = completo();
    s.torno.eixo = EixoFerramenta::XMais;
    s.centro = Ok(leva([0.; 3]));
    s.alvos.insert(5, Ok(AlvoGeo::Cilindro { a: leva([0., 0., 39.]), b: leva([0., 0., 60.]), raio: 8., interno: false }));
    let b = roda(&s, &m);
    assert_eq!(graves(&b), Vec::<String>::new());
    assert!((a.removido - b.removido).abs() < 0.5 && (a.tempo - b.tempo).abs() < 0.1, "{} {} / {} {}", a.removido, a.tempo, b.removido, b.tempo);
}

#[test]
fn sem_canal_o_alivio_sobra_e_o_aviso_diz() {
    let mut s = completo();
    s.torno.operacoes[3].ativa = false;
    let p = roda(&s, &malha(&EIXO));
    assert_eq!(graves(&p), Vec::<String>::new());
    assert!(p.comparacao.sobra_max > 1., "{:?}", p.comparacao);
    assert!(p.problemas.iter().any(|x| x.codigo == Codigo::SobraMaterial));
}

#[test]
fn canal_estreito_ou_fundo_demais_e_erro() {
    let mut s = completo();
    s.torno.operacoes[3].ferramenta.largura = 6.;
    assert!(roda(&s, &malha(&EIXO)).graves().any(|x| x.codigo == Codigo::NaoCabe && x.op == Some(4)));
    s.torno.operacoes[3].ferramenta.largura = 3.;
    s.torno.operacoes[3].ferramenta.alcance = 1.;
    let p = roda(&s, &malha(&EIXO));
    assert!(p.graves().any(|x| x.codigo == Codigo::MaisFundoQueOCorte && x.op == Some(4)));
    assert!(exportar(&p, &assinatura(&s)).is_err());
}

#[test]
fn rosca_pede_a_face_certa_e_rotacao_possivel() {
    let mut s = completo();
    s.alvos.remove(&5);
    assert!(roda(&s, &malha(&EIXO)).graves().any(|x| x.codigo == Codigo::Alvo && x.op == Some(5)));
    let mut s = completo();
    // 2 mm × 1500 rpm = 3000 mm/min numa máquina de 2000
    s.torno.operacoes[4].rpm = 1500.;
    assert!(roda(&s, &malha(&EIXO)).graves().any(|x| x.codigo == Codigo::Dados && x.op == Some(5)));
    let mut s = completo();
    s.torno.pos.rosca = PalavraRosca::G32F;
    let p = roda(&s, &malha(&EIXO));
    assert_eq!(graves(&p), Vec::<String>::new());
    assert!(p.gcode.texto.contains("G32 Z-21 F2"));
}

#[test]
fn castanha_na_peca_avisa_e_nao_deixa_bater() {
    let mut s = completo();
    (s.torno.sobra_tras, s.torno.preso) = (0., 20.);
    let p = roda(&s, &malha(&EIXO));
    assert_eq!(graves(&p), Vec::<String>::new());
    assert_eq!((p.montado.castanha_z, p.montado.limite), (-40., -39.));
    assert!(p.problemas.iter().any(|x| x.codigo == Codigo::Ajuste && x.texto.contains("castanha segura")));
    // segurando quase tudo não há o que tornear
    s.torno.preso = 60.;
    assert!(!graves(&roda(&s, &malha(&EIXO))).is_empty());
}

/// Confere um texto escrito à mão contra a peça.
fn confere(texto: &str) -> Vec<Codigo> {
    let s = completo();
    let p = roda(&s, &malha(&EIXO));
    let mut b = Barra::nova(p.montado.tras, p.montado.frente, p.montado.raio_bruto);
    let alvo = simula::alvo(&b, &p.peca.externo, &[]);
    let mut v = vec![];
    let o = &s.torno.operacoes[2];
    conferir(&codigo::ler(texto, true), &s.torno, &p.montado, &|_| Some(o), &mut b, &alvo, 0.02, &mut v, &|| false);
    v.iter().filter(|p| p.grave).map(|p| p.codigo).collect()
}

#[test]
fn programa_mexido_a_mao_e_pego() {
    let ini = "G21\nS500 M3\nG0 X40\nG0 Z5\n";
    assert_eq!(confere(&format!("{ini}G0 X31\nG1 Z-20 F100\nG0 X40\n")), vec![]);
    // Ø10 onde a peça tem Ø16: entra 3 mm
    assert_eq!(confere(&format!("{ini}G0 X10\nG1 Z-10 F100\n")), vec![Codigo::InvadeAPeca]);
    assert_eq!(confere(&format!("{ini}G0 X31\nG0 Z-20\n")), vec![Codigo::RapidoNoMaterial]);
    // a castanha está em −65
    assert_eq!(confere(&format!("{ini}G0 X31\nG1 Z-70 F100\n")), vec![Codigo::CaboNoMaterial]);
    assert_eq!(confere("G21\nG0 X40\nG0 Z5\nG0 X31\nG1 Z-2 F100\n"), vec![Codigo::CorteDesligado]);
    assert_eq!(confere("G21\nS500 M3\nG0 Z5\n"), vec![Codigo::PosicaoDesconhecida]);
}

#[test]
fn mudar_a_peca_ou_a_operacao_bloqueia_o_arquivo() {
    let s = completo();
    let p = roda(&s, &malha(&EIXO));
    assert!(exportar(&p, &assinatura(&s)).is_ok());
    let mut t = s.clone();
    t.torno.operacoes[1].passe = 0.5;
    assert!(exportar(&p, &assinatura(&t)).is_err());
    let mut t = s.clone();
    t.impressao = "outra".into();
    assert!(exportar(&p, &assinatura(&t)).is_err());
}

#[test]
fn peca_sem_eixo_ou_com_furo_diz_o_que_acontece() {
    let mut s = completo();
    s.centro = Err("sem cilindro".into());
    let e = calcular(&s, &malha(&EIXO), &|| false).unwrap().unwrap_err();
    assert!(e.mensagem(|t| t).contains("sem cilindro"));
    // tubo Ø40 com furo Ø20: o miolo de π·10²·50 = 15,7 cm³ fica para outra operação
    let tubo = [[-50., 10.], [-50., 20.], [0., 20.], [0., 10.], [-50., 10.]];
    let p = roda(&situacao(vec![OpTorno::nova(1, "", TipoTorno::Desbaste, 1)]), &malha(&tubo));
    let a = p.problemas.iter().find(|x| x.texto.contains("não redondas")).expect("avisa do furo");
    assert!(a.args[0].starts_with("15.") || a.args[0].starts_with("16"), "{:?}", a.args);
}
