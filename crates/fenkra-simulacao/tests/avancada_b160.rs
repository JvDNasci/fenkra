// SPDX-License-Identifier: LGPL-2.1-or-later
//! B160, B133 e B132: flambagem, contato, otimização topológica e a ponte para o CalculiX. Os casos com
//! fórmula fechada também rodam na tela (`validacao.rs`).

use fenkra_simulacao::contato::resolver_contato;
use fenkra_simulacao::externo::{self, ErroExterno, Opcoes};
use fenkra_simulacao::flambagem::resolver_flambagem;
use fenkra_simulacao::topologia::{otimizar, Pedido};
use fenkra_simulacao::validacao::{caixa, ACO};
use fenkra_simulacao::*;

fn modelo(malha: MalhaFechada, fixas: &[u32], cargas: Vec<Carga>, tamanho: f64) -> Modelo {
    Modelo { malha, material: ACO, fixas: fixas.to_vec(), cargas, tamanho }
}

fn forca(face: u32, vetor: [f64; 3]) -> Carga {
    Carga::Forca { faces: vec![face], vetor }
}

// ------------------------------------------------------------------ flambagem

/// Coluna 200 × 10 × 20 em balanço. O primeiro modo dobra no eixo fraco (Y), 20 529 N; o segundo, no
/// forte: I é 4 vezes maior, 82 247 N, e com o cortante 82 247/(1 + 82 247/1,282e7) = 81 723 N.
#[test]
fn coluna_flamba_primeiro_no_eixo_fraco() {
    let m = modelo(caixa(200., 10., 20.), &[0], vec![forca(1, [-1000., 0., 0.])], 5.);
    let f = resolver_flambagem(&m, &[], 2, &Controle::default()).unwrap();
    assert_eq!(f.modos.len(), 2);
    for (modo, (p, eixo)) in f.modos.iter().zip([(20_528.7, 1), (81_723., 2)]) {
        assert!((modo.fator * 1000. / p - 1.).abs() < 0.03, "{} contra {p}", modo.fator * 1000.);
        // a ponta anda 1 no eixo que dobra e quase nada no outro
        let i = (0..modo.forma.pos.len()).max_by(|a, b| modo.forma.pos[*a][0].total_cmp(&modo.forma.pos[*b][0])).unwrap();
        let d = modo.forma.desloc[i].map(f32::abs);
        assert!(d[eixo] > 0.95 && d[3 - eixo] < 0.05, "{d:?}");
    }
    // o cálculo estático vem junto: 1000 N em 200 mm²
    assert!((f.estatico.reacao_total[0] - 1000.).abs() < 0.1);
}

/// Dobro da carga, metade do fator. Puxada, a mesma coluna não flamba.
#[test]
fn fator_e_inverso_da_carga_e_tracao_nao_flamba() {
    let roda = |f: f64| resolver_flambagem(&modelo(caixa(100., 10., 10.), &[0], vec![forca(1, [f, 0., 0.])], 5.), &[], 1, &Controle::default()).unwrap();
    let (a, b) = (roda(-1000.), roda(-2000.));
    assert!((a.modos[0].fator / b.modos[0].fator - 2.).abs() < 1e-3);
    let t = roda(1000.);
    assert!(t.modos.first().is_none_or(|m| m.fator > 100. * a.modos[0].fator), "{:?}", t.modos.first().map(|m| m.fator));
}

// ------------------------------------------------------------------ contato

/// Tira apertada contra a base e erguida na ponta: a base devolve 0,5 N/mm · 200 mm − 30 N = 70 N, menos o
/// pouco que o engaste segura, e a parte solta tem 2P/q = 120 dos 200 mm.
#[test]
fn base_so_empurra_e_a_ponta_solta() {
    let cargas = vec![Carga::Pressao { faces: vec![5], valor: 0.05 }, forca(1, [0., 0., 30.])];
    let m = modelo(caixa(200., 10., 5.), &[0], cargas, 2.5);
    let c = resolver_contato(&m, &[], &[4], &Controle::default()).unwrap();
    assert!((c.resultado.reacao_total[2] - 70.).abs() < 0.1, "{:?}", c.resultado.reacao_total);
    assert!((c.forca[2] - 70.).abs() < 3.5, "{:?}", c.forca);
    assert!((c.encostada - 0.4).abs() < 0.08, "{}", c.encostada);
    assert!(c.resultado.desequilibrio < 1e-3, "{}", c.resultado.desequilibrio);
}

/// Puxada para longe da base, a peça se comporta como se a base não existisse; empurrada contra ela,
/// quase não anda.
#[test]
fn longe_da_base_e_o_balanco_de_sempre() {
    let roda = |f: f64| {
        let m = modelo(caixa(200., 10., 20.), &[0], vec![forca(1, [0., 0., f])], 10.);
        (resolver_contato(&m, &[], &[4], &Controle::default()).unwrap(), Interno.resolver(&m, &Controle::default()).unwrap())
    };
    let (c, livre) = roda(1000.);
    assert!((c.resultado.desloc_max / livre.desloc_max - 1.).abs() < 0.01, "{} contra {}", c.resultado.desloc_max, livre.desloc_max);
    let (c, livre) = roda(-1000.);
    assert!(c.resultado.desloc_max < 0.05 * livre.desloc_max);
    assert!(c.forca[2] > 0.);
}

// ------------------------------------------------------------------ otimização topológica

/// Balanço de 60 × 10 × 30 com força para baixo na ponta. A força ao contrário dá a mesma energia, então o
/// desenho ótimo é igual em cima e embaixo. O volume fecha em 40 %, e a forma fica bem mais rígida que o
/// mesmo volume espalhado por igual. Doze elementos na altura: com seis, o filtro de 1,5 elemento não deixa a
/// mesa de cima e a de baixo encherem, e o ótimo é só 39 % mais rígido.
#[test]
fn topologia_fecha_o_volume_e_sai_simetrica() {
    let m = modelo(caixa(60., 10., 30.), &[0], vec![forca(1, [0., 0., -1000.])], 2.5);
    let t = otimizar(&m, &[], &Pedido { fracao: 0.4, rodadas: 20, ..Default::default() }, &Controle::default()).unwrap();
    assert!((t.fracao - 0.4).abs() < 1e-3, "{}", t.fracao);
    assert!((t.fracao_malha - 0.4).abs() < 0.15, "{}", t.fracao_malha);
    assert!(t.flex_final < 0.6 * t.flex_uniforme && t.flex_final > t.flex_inteira, "{} {} {}", t.flex_inteira, t.flex_uniforme, t.flex_final);
    // soma dos volumes: 60·10·30
    assert!((t.densidades.iter().map(|d| d.volume).sum::<f64>() - 18_000.).abs() < 1e-6);
    for d in &t.densidades {
        let espelho = t.densidades.iter().find(|e| (e.centro[0] - d.centro[0]).abs() < 1e-6 && (e.centro[1] - d.centro[1]).abs() < 1e-6 && (e.centro[2] + d.centro[2] - 30.).abs() < 1e-6).unwrap();
        assert!((espelho.valor - d.valor).abs() < 0.05, "{d:?} {espelho:?}");
        // presa em x = 0 e carregada em x = 60: ali o material fica
        if d.centro[0] < 2.5 || d.centro[0] > 57.5 {
            assert_eq!(d.valor, 1.);
        }
    }
    assert_eq!(t.partes, 1);
    assert!((t.inteira.reacao_total[2] - 1000.).abs() < 0.5);
}

/// Só as pontas presas e carregadas já são 2 de 12 fatias (17 %): pedir 10 % diz isso.
#[test]
fn volume_impossivel_e_recusado() {
    let m = modelo(caixa(60., 10., 30.), &[0], vec![forca(1, [0., 0., -1000.])], 5.);
    for f in [0.1, 0., 1.2] {
        let r = otimizar(&m, &[], &Pedido { fracao: f, ..Default::default() }, &Controle::default());
        assert!(matches!(r, Err(ErroSim::Incompleto(_))), "{f}");
    }
}

// ------------------------------------------------------------------ ponte externa

fn barra() -> Modelo {
    modelo(caixa(100., 10., 20.), &[0], vec![forca(1, [2e4, 0., 0.])], 10.)
}

/// 10 × 1 × 2 blocos. Nós: cantos 11·2·3 = 66 e meios 10·2·3 + 11·1·3 + 11·2·2 = 137, no total 203. Na face
/// presa: 6 cantos e 7 meios.
#[test]
fn arquivo_de_entrada_da_barra() {
    let e = externo::entrada(&barra(), &Opcoes::default()).unwrap();
    assert_eq!((e.nos.len(), e.elementos.len(), e.presos.len()), (203, 20, 13));
    assert!(e.presos.iter().all(|n| e.nos[*n as usize - 1][0].abs() < 1e-9));
    assert!(e.erro_volume.abs() < 1e-9);
    let f = e.carga_total();
    assert!((f[0] - 2e4).abs() < 1e-6 && f[1].abs() < 1e-6 && f[2].abs() < 1e-6, "{f:?}");
    for c in ["*NODE,", "TYPE=C3D20", "*ELASTIC", "FIXA, 1, 3", "*STATIC", "*CLOAD", "*END STEP"] {
        assert!(e.texto.contains(c), "{c}");
    }
    assert!(!e.texto.contains("*PLASTIC") && !e.texto.contains("NLGEOM"));
    assert!(e.texto.lines().all(|l| l.split(',').count() <= 16));
    // mesmo modelo, mesmo arquivo
    assert_eq!(e.texto, externo::entrada(&barra(), &Opcoes::default()).unwrap().texto);
    let n = externo::entrada(&barra(), &Opcoes { plastico: true, grandes: true }).unwrap().texto;
    assert!(n.contains("*PLASTIC\n2.500000000e2, 0.") && n.contains("*STEP, NLGEOM"));
}

/// Número em 12 casas, como o programa grava.
fn e12(v: f64) -> String {
    let t = format!("{v:.5e}");
    let (m, e) = t.split_once('e').unwrap();
    format!("{:>12}", format!("{m}E{:+03}", e.parse::<i32>().unwrap()))
}

/// Resposta escrita à mão: tração uniforme de 100 MPa, u = x·100/2e5, reação de −20 000 N.
fn resposta(e: &externo::Entrada, tempo: f64) -> String {
    let mut t = format!("    1C\n  100CL  101{}         203                     0    1           1\n -4  DISP        4    1\n -5  D1          1    2    1    0\n", e12(tempo));
    for (i, p) in e.nos.iter().enumerate() {
        t += &format!(" -1{:10}{}{}{}\n", i + 1, e12(p[0] * 5e-4), e12(0.), e12(-0.));
    }
    t += &format!(" -3\n  100CL  101{}         203                     0    1           1\n -4  STRESS      6    1\n", e12(tempo));
    for i in 0..e.nos.len() {
        t += &format!(" -1{:10}{}{}\n", i + 1, e12(100.), e12(0.).repeat(5));
    }
    t + " -3\n 9999\n"
}

#[test]
fn resposta_do_programa_vira_resultado() {
    let e = externo::entrada(&barra(), &Opcoes::default()).unwrap();
    let dat = "\n total force (fx,fy,fz) for set FIXA and time  0.1000000E+01\n\n       -2.000000E+04  1.0E-09 -2.0E-09\n";
    let f = externo::ler_forca(dat).unwrap();
    let r = externo::resultado(&e, &externo::ler_frd(&resposta(&e, 1.)).unwrap(), f).unwrap();
    assert!((r.vm_max - 100.).abs() < 1e-3 && (r.desloc_max - 0.05).abs() < 1e-6, "{} {}", r.vm_max, r.desloc_max);
    assert!((r.reacao_total[0] + 2e4).abs() < 1e-3 && r.desequilibrio < 1e-6);
    // superfície: 2·(10·1 + 10·2 + 1·2) = 64 quadros de 6 triângulos, para fora
    assert_eq!(r.tri.len(), 64 * 6);
    let m = MalhaFechada { pos: r.pos.iter().map(|p| p.map(f64::from)).collect(), tri: r.tri.clone(), face: vec![0; r.tri.len()] };
    assert!((m.volume() - 20_000.).abs() < 0.1, "{}", m.volume());
}

#[test]
fn resposta_incompleta_nao_passa() {
    let e = externo::entrada(&barra(), &Opcoes::default()).unwrap();
    let c = externo::ler_frd(&resposta(&e, 0.6)).unwrap();
    assert!(matches!(externo::resultado(&e, &c, [0.; 3]), Err(ErroExterno::Resultado(t)) if t.contains("60 %")));
    assert!(externo::ler_frd("  100CL  101 1.00000E+00\n").is_err());
    assert!(externo::ler_frd(" -4  DISP        4    1\n -1         1 1.0\n").is_err());
    assert_eq!(externo::ler_forca("nada"), None);
    assert_eq!(externo::achar("D:/pasta/que/nao/existe"), None);
}

/// Com o programa instalado (`FENKRA_CCX` ou PATH), a barra puxada: 100 MPa longe do engaste.
#[test]
fn barra_no_calculix_se_houver() {
    let Some(p) = externo::achar("") else {
        println!("CalculiX não instalado: teste pulado");
        return;
    };
    let pasta = std::env::temp_dir().join(format!("fenkra-ccx-teste-{}", std::process::id()));
    let e = externo::entrada(&barra(), &Opcoes::default()).unwrap();
    let r = externo::rodar(&p, &pasta, &e, &Controle::default());
    let _ = std::fs::remove_dir_all(&pasta);
    let r = r.unwrap();
    assert!((r.reacao_total[0] + 2e4).abs() < 20. && r.desequilibrio < 1e-3, "{r:?}");
    let ponta = r.pos.iter().zip(&r.vm).filter(|(p, _)| p[0] > 99.9).map(|x| f64::from(*x.1)).fold(0., f64::max);
    assert!((ponta - 100.).abs() < 2., "{ponta}");
}
