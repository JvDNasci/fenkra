// SPDX-License-Identifier: LGPL-2.1-or-later
//! B158: formas conhecidas, com ruído de semente fixa, voltam com raio, normal e desvio certos.

use crate::corpo_malha::{corpos_de_malha, embutir};
use crate::geo3d::*;
use crate::malha_primitivas::{Amostra, Primitiva};
use crate::reversa::*;
use crate::reversa_esboco::secao_para_esboco;
use crate::reversa_nurbs;
use crate::{origin_frame, recompute, Status};
use fenkra_core::malha::{MeshCloud, MeshOp, MeshOpKind};
use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_malha::nuvem::Ruido;
use fenkra_malha::Malha;

use std::f64::consts::TAU;

const RUIDO: f64 = 0.01;
/// maior distância que o ruído por eixo pode dar: 0,01 √3
const FOLGA: f64 = 0.0174;

fn com_malha(d: &mut Document, m: &Malha) -> Id {
    let dados = embutir(d, m);
    d.add_feature(FeatureKind::MeshImport(MeshImport { path: "peça.stl".into(), solid: false, corpo: true, dados }))
}

/// Pontos de uma forma dada por parâmetros, com a normal exata e ruído ao longo dela.
fn amostrar(n: usize, ruido: f64, f: impl Fn(f64, f64) -> (V3, V3)) -> Amostra {
    let mut r = Ruido::novo(99);
    let mut a = Amostra { pts: vec![], nrm: vec![] };
    for _ in 0..n {
        let (p, q) = f((r.proximo() + 1.) / 2., (r.proximo() + 1.) / 2.);
        a.pts.push(add(p, mul(q, ruido * r.proximo())));
        a.nrm.push(q);
    }
    a
}

#[test]
fn cilindro_cone_esfera_e_plano_voltam_do_ruido() {
    // longe da origem e com eixo inclinado
    let o = [500., -300., 120.];
    let z = unit([1., 2., 2.]).unwrap();
    let (x, y) = crate::malha_primitivas::base(z);
    let roda = |t: f64| add(mul(x, t.cos()), mul(y, t.sin()));

    // cilindro de raio 25, 60 de altura, 120 graus de volta
    let a = amostrar(3000, 0.02, |u, v| {
        let e = roda(u * 2. * std::f64::consts::PI / 3.);
        (add(o, add(mul(e, 25.), mul(z, 60. * v))), e)
    });
    let c = ajustar(&a, None).unwrap();
    assert_eq!(c.tipo, Tipo::Cilindro, "{c:?}");
    assert!((c.raio().unwrap() - 25.).abs() < 0.01, "{c:?}");
    let Primitiva::Cilindro { eixo, .. } = c.forma else { panic!() };
    assert!(dot(eixo, z).abs() > 0.999_999);
    // o ruído vai até 0,02 ao longo da normal; o desvio medido não pode passar muito disso
    assert!(c.maximo < 0.024 && c.rms < 0.013, "{c:?}");
    assert!((c.cobertura - 120.).abs() < 1. && !c.arco_curto());
    assert!((c.faixa[1] - c.faixa[0] - 60.).abs() < 0.2);

    // esfera de raio 18, só uma calota de 60 graus de abertura
    let a = amostrar(2000, 0.02, |u, v| {
        let (s, k) = (v * std::f64::consts::FRAC_PI_3).sin_cos();
        let e = add(mul(roda(u * TAU), s), mul(z, k));
        (add(o, mul(e, 18.)), e)
    });
    let e = ajustar(&a, None).unwrap();
    assert_eq!(e.tipo, Tipo::Esfera, "{e:?}");
    assert!((e.raio().unwrap() - 18.).abs() < 0.02, "{e:?}");
    let Primitiva::Esfera { c: centro, .. } = e.forma else { panic!() };
    assert!(dist(centro, o) < 0.02);

    // cone de semiângulo 20 graus, de 30 a 80 mm do ápice
    let ang = 20f64.to_radians();
    let a = amostrar(3000, 0.02, |u, v| {
        let (e, h) = (roda(u * TAU), 30. + 50. * v);
        (add(o, add(mul(z, h), mul(e, h * ang.tan()))), sub(mul(e, ang.cos()), mul(z, ang.sin())))
    });
    let k = ajustar(&a, None).unwrap();
    assert_eq!(k.tipo, Tipo::Cone, "{k:?}");
    assert!((k.semiangulo().unwrap() - 20.).abs() < 0.02, "{k:?}");
    let Primitiva::Cone { apice, eixo, .. } = k.forma else { panic!() };
    assert!(dist(apice, o) < 0.05 && dot(eixo, z) > 0.999_999, "{k:?}");

    let a = amostrar(1000, 0.02, |u, v| (add(o, add(mul(x, 50. * u), mul(y, 40. * v))), z));
    let p = ajustar(&a, None).unwrap();
    assert_eq!(p.tipo, Tipo::Plano, "{p:?}");
    let Primitiva::Plano { n, .. } = p.forma else { panic!() };
    assert!(dot(n, z) > 0.999_999);
    // o tipo pedido vale mesmo quando a forma mais simples serviria, e o erro aparece
    assert!(ajustar(&Amostra { pts: vec![[0.; 3]; 3], nrm: vec![z; 3] }, None).is_err());
}

#[test]
fn ponto_solto_nao_muda_o_raio_mas_aparece_no_desvio() {
    let mut a = amostrar(1000, 0.01, |u, v| {
        let (s, c) = (u * TAU).sin_cos();
        ([10. * c, 10. * s, 30. * v], [c, s, 0.])
    });
    for i in 0..20 {
        a.pts[i * 50] = add(a.pts[i * 50], mul(a.nrm[i * 50], 2.));
    }
    let c = ajustar(&a, Some(Tipo::Cilindro)).unwrap();
    assert!((c.raio().unwrap() - 10.).abs() < 0.005, "{c:?}");
    assert_eq!(c.descartados, 20);
    assert!(c.maximo > 1.9, "o desvio máximo conta o ponto descartado: {c:?}");
}

/// Peça de exemplo: topo, ressalto de raio 15, anel, calota de raio 12, quatro lados e fundo.
#[test]
fn peca_medida_separa_em_nove_regioes() {
    let m = malha_de_exemplo(RUIDO);
    assert!(m.fechada());
    let r = segmentar(&m, &OpcoesRegioes::default()).unwrap();
    assert_eq!(r.itens.len(), 9, "{:?}", r.itens.iter().map(Vec::len).collect::<Vec<_>>());
    assert!(r.soltos() < m.tris.len() / 200);
    let v: Vec<Ajuste> = (0..9).map(|i| ajustar(&amostra(&m, &r, i).unwrap(), None).unwrap()).collect();
    let de = |t: Tipo| v.iter().filter(|a| a.tipo == t).collect::<Vec<_>>();
    assert_eq!((de(Tipo::Plano).len(), de(Tipo::Cilindro).len(), de(Tipo::Esfera).len()), (7, 1, 1), "{v:?}");
    assert!((de(Tipo::Cilindro)[0].raio().unwrap() - 15.).abs() < 0.05);
    assert!((de(Tipo::Esfera)[0].raio().unwrap() - 12.).abs() < 0.05);
    assert!(v.iter().all(|a| a.maximo < 2. * FOLGA), "{v:?}");
}

/// Plano que vira cilindro sem quina: só a curvatura separa os dois.
#[test]
fn curvatura_separa_o_plano_do_cilindro_tangente() {
    let mut m = Malha::default();
    // 40 mm retos e um quarto de volta de raio 10, em passos de 1 mm e de 4,5 graus, com 30 de largura
    let perfil: Vec<[f64; 2]> = (0..=40).map(|i| [f64::from(i), 0.]).chain((1..=20).map(|i| (f64::from(i) * 4.5).to_radians()).map(|t| [40. + 10. * t.sin(), 10. - 10. * t.cos()])).collect();
    for j in 0..=30 {
        m.pos.extend(perfil.iter().map(|p| [p[0], f64::from(j), p[1]]));
    }
    let w = perfil.len() as u32;
    for j in 0..30 {
        for i in 0..w - 1 {
            let k = j * w + i;
            m.tris.extend([[k, k + 1, k + w + 1], [k, k + w + 1, k + w]]);
        }
    }
    assert_eq!(segmentar(&m, &OpcoesRegioes::default()).unwrap().itens.len(), 1, "a normal sozinha não separa");
    let r = segmentar(&m, &OpcoesRegioes { curvatura: 0.03, ..Default::default() }).unwrap();
    let v: Vec<Ajuste> = (0..r.itens.len()).map(|i| ajustar(&amostra(&m, &r, i).unwrap(), None).unwrap()).collect();
    assert_eq!(v[0].tipo, Tipo::Plano, "{v:?}");
    let c = v.iter().find(|a| a.tipo == Tipo::Cilindro).expect("cilindro");
    assert!((c.raio().unwrap() - 10.).abs() < 0.05, "{c:?}");
}

#[test]
fn nuvem_da_caixa_da_seis_planos() {
    // 40 x 30 x 20 com um ponto por milímetro em cada face
    let mut r = Ruido::novo(5);
    let l = [40, 30, 20];
    let mut m = Malha::default();
    for e in 0..3 {
        let (a, b) = ((e + 1) % 3, (e + 2) % 3);
        for lado in 0..2 {
            for i in 1..l[a] {
                for j in 1..l[b] {
                    let mut p = [0.; 3];
                    p[e] = f64::from(lado * l[e]) + RUIDO * r.proximo();
                    p[a] = f64::from(i);
                    p[b] = f64::from(j);
                    m.pos.push(p);
                }
            }
        }
    }
    let s = segmentar(&m, &OpcoesRegioes::default()).unwrap();
    assert_eq!(s.itens.len(), 6, "{:?}", s.itens.iter().map(Vec::len).collect::<Vec<_>>());
    for i in 0..6 {
        let a = ajustar(&amostra(&m, &s, i).unwrap(), None).unwrap();
        let Primitiva::Plano { n, .. } = a.forma else { panic!("{a:?}") };
        assert!(n.iter().any(|x| x.abs() > 0.9999), "{n:?}");
        assert!(a.rms < RUIDO, "{a:?}");
    }
}

#[test]
fn ajustes_viram_superficies_editaveis() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let m = malha_de_exemplo(RUIDO);
    let r = segmentar(&m, &OpcoesRegioes::default()).unwrap();
    let mut d = Document::new("reversa");
    com_malha(&mut d, &m);
    let mut ids = vec![];
    for i in 0..r.itens.len() {
        let a = ajustar(&amostra(&m, &r, i).unwrap(), None).unwrap();
        ids.push((a, criar(&mut d, &a, Saida::Superficie, a.tipo.nome()).unwrap()));
        ids.push((a, criar(&mut d, &a, Saida::Referencia, "Apoio").unwrap()));
    }
    // cone de 45 graus com ápice na origem, de 10 a 30 de altura: raio 30 em cima
    let cone = Ajuste { tipo: Tipo::Cone, forma: Primitiva::Cone { apice: [0.; 3], eixo: [0., 0., 1.], ang: std::f64::consts::FRAC_PI_4 }, faixa: [10., 30.], ..ids[0].0 };
    let k = criar(&mut d, &cone, Saida::Superficie, "Cone").unwrap();
    let res = recompute(&d);
    for (a, id) in &ids {
        assert_eq!(res.status[id], Status::Ok, "{a:?}");
    }
    assert_eq!(res.status[&k], Status::Ok);
    let malha = |id: Id| &res.surfaces.iter().find(|s| s.id == id).expect("superfície").mesh;
    let maior = |id: Id| malha(id).positions.chunks_exact(3).map(|p| p[0].hypot(p[1])).fold(0f32, f32::max);
    assert!((maior(k) - 30.).abs() < 0.01, "{}", maior(k));
    let c = ids.iter().find(|(a, _)| a.tipo == Tipo::Cilindro).unwrap().1;
    // raio 15 em volta do eixo Z, de z = 12 a z = 32
    assert!((maior(c) - 15.).abs() < 0.05, "{}", maior(c));
    let z: Vec<f32> = malha(c).positions.chunks_exact(3).map(|p| p[2]).collect();
    assert!((z.iter().copied().fold(f32::MAX, f32::min) - 12.).abs() < 0.05 && (z.iter().copied().fold(0., f32::max) - 32.).abs() < 0.05);
    // o raio é um número do documento: mudar para 20 muda a superfície
    if let RefKind::SurfCylinder { radius, .. } = &mut d.references.iter_mut().find(|r| r.id == c).unwrap().kind {
        *radius = "20".into();
    }
    let novo = recompute(&d);
    let p = &novo.surfaces.iter().find(|s| s.id == c).unwrap().mesh.positions;
    assert!((p.chunks_exact(3).map(|p| p[0].hypot(p[1])).fold(0f32, f32::max) - 20.).abs() < 0.05);
    // grava e abre igual
    let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(recompute(&volta).surfaces.len(), novo.surfaces.len());
}

#[test]
fn secao_traz_retangulo_e_circulo_ao_esboco() {
    let m = malha_de_exemplo(RUIDO);
    let corta = |z: f64| {
        let mut d = Document::new("secao");
        let pl = d.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), &z.to_string());
        let (id, r) = secao_para_esboco(&mut d, &m, PlaneRef::Datum(pl), &origin_frame(OriginPlane::XY).offset(z), 0.05).unwrap();
        let FeatureKind::Sketch(s) = &d.features.iter().find(|f| f.id == id).unwrap().kind else { panic!() };
        (s.data.clone(), r)
    };
    // z = 6: contorno da placa, 80 x 60
    let (s, r) = corta(6.);
    assert_eq!((r.linhas, r.retas, r.arcos, r.circulos, r.curvas, r.abertas), (1, 4, 0, 0, 0, 0), "{r:?}");
    assert!(r.maximo < 0.05);
    assert_eq!(s.points.len(), 4, "as retas dividem os cantos");
    for p in &s.points {
        assert!((p.x.abs() - 40.).abs() < 0.05 && (p.y.abs() - 30.).abs() < 0.05, "{p:?}");
    }
    assert_eq!(s.loops().0.len(), 1, "o contorno fecha");
    // z = 22: ressalto de raio 15
    let (s, r) = corta(22.);
    assert_eq!((r.linhas, r.circulos), (1, 1), "{r:?}");
    let Curve::Circle { r: raio, .. } = s.curves[0].geom else { panic!() };
    assert!((raio - 15.).abs() < 0.05, "{raio}");
    // fora da peça
    let mut d = Document::new("fora");
    let e = secao_para_esboco(&mut d, &m, PlaneRef::Origin(OriginPlane::XY), &origin_frame(OriginPlane::XY).offset(500.), 0.05).unwrap_err();
    assert!(e.contains("não corta"), "{e}");
    assert!(d.features.is_empty());
}

#[test]
fn nuvem_no_documento_limpa_alinha_e_volta() {
    let mut m = Malha { pos: (0..900).map(|i| [f64::from(i % 30), f64::from(i / 30), 0.]).collect(), ..Default::default() };
    m.pos.push([15., 15., 40.]);
    let mut d = Document::new("nuvem");
    com_malha(&mut d, &m);
    let n = d.add_feature(FeatureKind::MeshOp(MeshOp { op: MeshOpKind::Nuvem(MeshCloud { limpar: true, vizinhos: "8".into(), sigma: "3".into(), reduzir: true, passo: "3".into() }) }));
    let mv = d.add_feature(FeatureKind::MeshOp(MeshOp { op: MeshOpKind::Mover { m: [1., 0., 0., 5., 0., 1., 0., 0., 0., 0., 1., 2.], nota: String::new() } }));
    let r = recompute(&d);
    assert!(!matches!(r.status[&n], Status::Error(_)), "{:?}", r.status[&n]);
    assert!(!matches!(r.status[&mv], Status::Error(_)), "{:?}", r.status[&mv]);
    assert_eq!(r.bodies.len(), 1);
    // 900 pontos em cubos de 3 x 3: 100; o primeiro centro (1, 1, 0) anda 5 em x e 2 em z
    let c = corpos_de_malha(&d);
    let p = &c[0].entrada.malha.pos;
    assert_eq!(p.len(), 100);
    assert!(dist(p[0], [6., 1., 2.]) < 1e-9, "{:?}", p[0]);
    let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(corpos_de_malha(&volta)[0].entrada.malha.pos, *p);
    // comando de malha em nuvem diz o que fazer, e matriz que deforma é recusada
    let dec = d.add_feature(FeatureKind::MeshOp(MeshOp { op: MeshOpKind::Decimar(Default::default()) }));
    assert!(matches!(&recompute(&d).status[&dec], Status::Error(e) if e.contains("nuvem de pontos")));
    d.features.pop();
    let ruim = d.add_feature(FeatureKind::MeshOp(MeshOp { op: MeshOpKind::Mover { m: [2.; 12], nota: String::new() } }));
    assert!(matches!(&recompute(&d).status[&ruim], Status::Error(e) if e.contains("deforma")));
}

#[test]
fn distancias_medem_o_deslocamento() {
    let m = malha_de_exemplo(0.);
    let mut alvo = m.clone();
    alvo.pos.iter_mut().for_each(|p| p[2] -= 0.5);
    let d = distancias(&m, &alvo).unwrap();
    let maior = d.iter().copied().fold(0f32, f32::max);
    assert!((maior - 0.5).abs() < 1e-4, "{maior}");
    assert!(distancias(&m, &Malha::default()).is_err());
}

#[test]
fn lombada_vira_nurbs_dentro_da_tolerancia_e_e_recusada_abaixo_do_ruido() {
    let m = reversa_nurbs::lombada_de_exemplo(0.02);
    let r = segmentar(&m, &OpcoesRegioes::default()).unwrap();
    assert_eq!(r.itens.len(), 1);
    let a = amostra(&m, &r, 0).unwrap();
    let n = reversa_nurbs::ajustar(&a, 0.05).unwrap();
    assert!(n.maximo <= 0.05 && n.rms < 0.02, "{} {}", n.maximo, n.rms);
    // a superfície passa pela forma sem ruído: topo em (40, 0, 6)
    let mut perto = f64::MAX;
    for i in 0..=200 {
        for j in 0..=200 {
            perto = perto.min(dist(n.face.ponto(f64::from(i) / 200., f64::from(j) / 200.), [40., 0., 6.]));
        }
    }
    // a grade de medida tem passo de 0,4 mm: o ponto mais perto fica a menos de 0,3
    assert!(perto < 0.3, "{perto}");
    // nenhuma superfície lisa chega a 0,002 mm de pontos com 0,02 de ruído
    let e = reversa_nurbs::ajustar(&a, 0.002).unwrap_err();
    assert!(e.contains("acima da tolerância"), "{e}");
    // região que dá a volta não é altura sobre um plano
    let esfera = amostrar(2000, 0., |u, v| {
        let (s, c) = (v * std::f64::consts::PI).sin_cos();
        let e = [s * (TAU * u).cos(), s * (TAU * u).sin(), c];
        (mul(e, 10.), e)
    });
    assert!(reversa_nurbs::ajustar(&esfera, 1.).unwrap_err().contains("regiões menores"));
}

#[test]
fn nurbs_entra_no_documento_como_superficie() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let m = reversa_nurbs::lombada_de_exemplo(0.02);
    let r = segmentar(&m, &OpcoesRegioes::default()).unwrap();
    let n = reversa_nurbs::ajustar(&amostra(&m, &r, 0).unwrap(), 0.05).unwrap();
    let mut d = Document::new("nurbs");
    let id = reversa_nurbs::criar(&mut d, &n, "Lombada").unwrap();
    let res = recompute(&d);
    assert_eq!(res.status[&id], Status::Ok);
    let malha = &res.surfaces.iter().find(|s| s.id == id).unwrap().mesh;
    // caixa de 80 x 50 com 6 de altura
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in malha.positions.chunks_exact(3) {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    for (i, (a, b)) in [(0., 80.), (-25., 25.), (0., 6.)].into_iter().enumerate() {
        assert!((lo[i] - a).abs() < 0.1 && (hi[i] - b).abs() < 0.1, "{lo:?} {hi:?}");
    }
    // desvio medido de novo, contra a face que o kernel devolveu
    let alvo = Malha {
        pos: malha.positions.chunks_exact(3).map(|p| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]).collect(),
        tris: malha.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect(),
        ..Default::default()
    };
    let maior = distancias(&m, &alvo).unwrap().into_iter().fold(0f32, f32::max);
    assert!(maior < 0.15, "{maior}");
    let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(recompute(&volta).status[&id], Status::Ok);
}
