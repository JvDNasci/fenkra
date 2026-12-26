// SPDX-License-Identifier: LGPL-2.1-or-later
//! ADR 0165: todo filete passa por uma conferência, as faces divididas são unidas antes e o filete de um
//! pino encostado na borda sai aparado nela.
//!
//! Volumes de conta fechada: numa aresta reta a 90 graus o filete muda r²(1 − π/4) por milímetro; no pino
//! encostado na borda, a parte do anel que fica sobre a placa é integrada por fatias de raio constante.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_kernel::Shape;
use fenkra_solidos::filete_camadas::{self as fc, Defeito};
use fenkra_solidos::{final_shape, recompute, Status};
use std::f64::consts::PI;

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);
type V3 = [f64; 3];

fn canto(r: f64) -> f64 {
    r * r * (1. - PI / 4.)
}

/// Caixa 40 x 30 x 20 feita de triângulos: cada lado chega dividido em duas faces no mesmo plano.
fn caixa_de_triangulos() -> Shape {
    let v = |i: usize| [if i & 1 > 0 { 40. } else { 0. }, if i & 2 > 0 { 30. } else { 0. }, if i & 4 > 0 { 20. } else { 0. }];
    let lados = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let mut t: Vec<f64> = vec![];
    for q in lados {
        for i in [q[0], q[1], q[2], q[0], q[2], q[3]] {
            t.extend(v(i));
        }
    }
    Shape::from_mesh(&t, true).expect("caixa de triângulos")
}

fn caixa() -> Shape {
    let mut d = Document::new("caixa");
    let sk = sk_rect(&mut d, XY, [0., 0.], [40., 30.]);
    d.add_feature(ext(sk, BoolOp::Add, "20"));
    final_shape(&d).expect("caixa")
}

/// A aresta em pé do canto (40, 30).
const EM_PE: V3 = [40., 30., 10.];

/// Caixa dos vértices da malha: a do kernel sai larga em volta de esferas e toros.
fn caixa_medida(s: &Shape) -> (V3, V3) {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in s.mesh(0.01).expect("malha").positions.chunks_exact(3) {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i] as f64);
            hi[i] = hi[i].max(p[i] as f64);
        }
    }
    (lo, hi)
}

fn mede(s: &Shape, volume: f64, lo: V3, hi: V3) {
    assert!(s.is_valid());
    let v = s.mass().volume;
    assert!((v - volume).abs() < 1e-6 * volume, "volume {v}, esperado {volume}");
    let (a, b) = caixa_medida(s);
    for i in 0..3 {
        assert!((a[i] - lo[i]).abs() < 1e-3 && (b[i] - hi[i]).abs() < 1e-3, "caixa {a:?} {b:?}, esperada {lo:?} {hi:?}");
    }
}

fn texto_de_defeito(a: &Option<String>) -> bool {
    a.as_deref().is_some_and(|a| Defeito::TODOS.iter().any(|d| d.texto() == a))
}

#[test]
fn faces_divididas_saem_com_o_volume_certo() {
    if !kernel_disponivel() {
        return;
    }
    let s = caixa_de_triangulos();
    for r in [1., 5., 12.] {
        let (x, aviso) = fc::por_arestas(&s, r, &[EM_PE], true).expect("filete");
        mede(&x, 24000. - canto(r) * 20., [0.; 3], [40., 30., 20.]);
        assert_eq!(aviso.as_deref(), Some(fc::AVISO_EMENDAS), "r = {r}");
        // sem as camadas, o que o kernel devolve está errado: nunca sai calado
        if let Ok((x, aviso)) = fc::por_arestas(&s, r, &[EM_PE], false) {
            let certo = (x.mass().volume - 24000. + canto(r) * 20.).abs() < 1e-3 * canto(r) * 20.;
            assert!(certo || texto_de_defeito(&aviso), "r = {r}: volume {} sem aviso", x.mass().volume);
        }
    }
}

#[test]
fn unir_emendas_guarda_o_nome_das_faces() {
    if !kernel_disponivel() {
        return;
    }
    let s = caixa_de_triangulos();
    let n = s.face_count() as i32;
    assert_eq!(n, 12);
    let tags: Vec<i32> = (0..n).collect();
    let (x, out) = s.filete_unir_emendas_tagged(&[EM_PE], 1., &tags).expect("união");
    // as quatro faces que chegam à aresta viram inteiras; as outras duas continuam divididas
    assert_eq!(x.face_count(), 8);
    mede(&x, 24000., [0.; 3], [40., 30., 20.]);
    let (antes, depois) = (s.topology().unwrap(), x.topology().unwrap());
    for (f, t) in depois.faces.iter().zip(&out) {
        let velha = &antes.faces[usize::try_from(*t).expect("face sem nome")];
        let k = (0..3).find(|k| velha.dir[*k].abs() > 0.999).unwrap();
        assert!((f.point[k] - velha.point[k]).abs() < 1e-6 && f.dir[k].abs() > 0.999, "a face {t} mudou de plano");
    }
    // peça sem emenda: nada a unir
    let b = caixa();
    assert!(b.filete_unir_emendas_tagged(&[EM_PE], 1., &[0; 6]).is_err());
}

/// Placa 60 x 60 x 10 centrada, com um pino de raio 10 e altura 30 que encosta na borda x = 30.
fn pino_na_borda() -> Document {
    let mut d = Document::new("pino na borda");
    let sk = sk_rect(&mut d, XY, [-30., -30.], [30., 30.]);
    d.add_feature(ext(sk, BoolOp::Add, "10"));
    let c = sk_circulos(&mut d, XY, &[([20., 0.], 10.)]);
    d.add_feature(ext(c, BoolOp::Add, "30"));
    d
}

/// O que o filete de raio `r` soma no pé do pino: em cada raio ρ, a altura do arco vezes o comprimento do
/// círculo que ainda está sobre a placa (a borda fica a 10 do eixo).
fn anel_aparado(r: f64) -> f64 {
    let n = 200_000;
    (0..n)
        .map(|i| {
            let x = 10. + r * (i as f64 + 0.5) / n as f64;
            let h = r - (r * r - (10. + r - x).powi(2)).max(0.).sqrt();
            h * x * (2. * PI - 2. * (10. / x).acos())
        })
        .sum::<f64>()
        * r
        / n as f64
}

fn pe_do_pino(s: &Shape) -> Vec<V3> {
    let topo = s.topology().expect("topologia");
    topo.edge_mids.iter().filter(|m| (m[2] - 10.).abs() < 1e-3 && (m[0] - 20.).hypot(m[1]) < 10.01 && m[0] < 29.9).copied().collect()
}

#[test]
fn pino_encostado_na_borda_sai_aparado_nela() {
    if !kernel_disponivel() {
        return;
    }
    let base = 36000. + PI * 100. * 20.;
    for r in [1., 4.] {
        let mut d = pino_na_borda();
        let s = final_shape(&d).unwrap();
        assert!((s.mass().volume - base).abs() < 1e-3);
        let m = pe_do_pino(&s);
        assert!(!m.is_empty());
        let (x, _) = fc::por_arestas(&s, r, &m, true).expect("filete");
        mede(&x, base + anel_aparado(r), [-30., -30., 0.], [30., 30., 30.]);
        let id = d.add_feature(filete(&r.to_string(), m, vec![]));
        let res = recompute(&d);
        assert_eq!(res.status[&id], Status::Warning(fc::AVISO_BORDA.into()), "r = {r}");
        assert!((volume_total(&res) - base - anel_aparado(r)).abs() < 0.05);
    }
}

fn erro(d: &Document, id: Id) -> String {
    match &recompute(d).status[&id] {
        Status::Error(m) => m.clone(),
        x => panic!("esperava erro: {x:?}"),
    }
}

#[test]
fn o_que_nao_sai_diz_a_aresta_o_motivo_e_o_raio_maximo() {
    if !kernel_disponivel() {
        return;
    }
    // o pino tem 20 de altura sobre a placa: raio 25 não encosta nele
    let mut d = pino_na_borda();
    let m = pe_do_pino(&final_shape(&d).unwrap());
    let id = d.add_feature(filete("25", m, vec![]));
    let e = erro(&d, id);
    assert!(e.contains("na aresta que passa por (") && e.contains("raio é grande demais"), "{e}");
    let maior = e.split("que cabe nesta seleção é ≈").nth(1).expect("raio máximo na mensagem");
    let maior: f64 = maior.split(|c: char| !(c.is_ascii_digit() || c == '.')).next().unwrap().parse().unwrap();
    assert!((4. ..=20.).contains(&maior), "{e}");

    // borda redonda: disco de raio 30 com o pino encostado por dentro
    let mut d = Document::new("disco");
    let c = sk_circulos(&mut d, XY, &[([0., 0.], 30.)]);
    d.add_feature(ext(c, BoolOp::Add, "10"));
    let c = sk_circulos(&mut d, XY, &[([20., 0.], 10.)]);
    d.add_feature(ext(c, BoolOp::Add, "30"));
    let m = pe_do_pino(&final_shape(&d).unwrap());
    let id = d.add_feature(filete("4", m, vec![]));
    let e = erro(&d, id);
    assert!(e.contains("na aresta que passa por (") && e.contains("borda curva"), "{e}");
}

/// Resultado errado entregue de propósito no lugar do primeiro caminho.
#[test]
fn resultado_errado_nunca_sai_calado() {
    if !kernel_disponivel() {
        return;
    }
    let s = caixa();
    let tags = [0; 6];
    let filete_de = |r: f64| s.edges_tagged(r, &[EM_PE], 1., false, &tags).unwrap().0;
    let chanfro = s.edges_tagged(5., &[EM_PE], 1., true, &tags).unwrap().0;
    // o certo passa sem aviso
    let (x, aviso) = fc::aceitar_de(&s, Ok(filete_de(5.)), 5., &[EM_PE], false).unwrap();
    mede(&x, 24000. - canto(5.) * 20., [0.; 3], [40., 30., 20.]);
    assert_eq!(aviso, None);
    // outro raio ou um chanfro no lugar do filete: o volume denuncia
    for ruim in [filete_de(5.1), chanfro.clone()] {
        let (_, aviso) = fc::aceitar_de(&s, Ok(ruim), 5., &[EM_PE], false).unwrap();
        assert_eq!(aviso.as_deref(), Some(Defeito::Volume.texto()));
    }
    // a peça intocada é erro, não aviso
    let e = fc::aceitar_de(&s, Ok(s.clone()), 5., &[EM_PE], false).err().expect("a peça não mudou");
    assert_eq!(e, Defeito::NadaMudou.texto());
    // com as camadas, o resultado errado é trocado por um certo, e o aviso diz o que foi feito
    let (x, aviso) = fc::aceitar_de(&s, Ok(chanfro), 5., &[EM_PE], true).unwrap();
    mede(&x, 24000. - canto(5.) * 20., [0.; 3], [40., 30., 20.]);
    assert!(aviso.is_some() && !texto_de_defeito(&aviso), "{aviso:?}");
}

/// Na aresta redonda a conta de volume é uma faixa: quem pega o raio trocado é a superfície.
#[test]
fn raio_trocado_na_aresta_redonda_e_visto_na_superficie() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("cilindro");
    d.add_feature(primitiva(PrimKind::Cilindro, "10", "30", "0", "0"));
    let s = final_shape(&d).unwrap();
    let topo = s.topology().unwrap();
    let m: Vec<V3> = topo.edge_mids.iter().filter(|m| (m[2] - 30.).abs() < 1e-6).copied().collect();
    assert_eq!(m.len(), 1);
    let tags = vec![0; s.face_count() as usize];
    let feito = |r: f64| s.edges_tagged(r, &m, 1., false, &tags).unwrap().0;
    assert_eq!(fc::conferir(&s, &feito(3.), 3., &m), None);
    assert_eq!(fc::conferir(&s, &feito(3.1), 3., &m), Some(Defeito::Raio));
}
