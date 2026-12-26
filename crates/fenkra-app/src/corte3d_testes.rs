// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;

/// Caixa fechada de `lo` a `hi`, 12 triângulos.
fn caixa(lo: Vec3, hi: Vec3) -> (Vec<f32>, Vec<u32>) {
    let p: Vec<f32> = (0..8).flat_map(|c| [if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z }]).collect();
    let q = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    (p, q.iter().flat_map(|f| [f[0], f[1], f[2], f[0], f[2], f[3]]).collect())
}

fn junta(a: (Vec<f32>, Vec<u32>), b: (Vec<f32>, Vec<u32>)) -> (Vec<f32>, Vec<u32>) {
    let base = a.0.len() as u32 / 3;
    ([a.0, b.0].concat(), a.1.into_iter().chain(b.1.into_iter().map(|i| i + base)).collect())
}

#[test]
fn secao_da_caixa_tem_a_area_do_retangulo_em_qualquer_eixo() {
    let (p, i) = caixa(Vec3::ZERO, Vec3::new(80., 40., 20.));
    // 80 x 40, 80 x 20 e 40 x 20
    for (n, area_certa) in [(Vec3::Z, 3200.), (Vec3::Y, 1600.), (Vec3::X, 800.)] {
        let s = segmentos(&p, &i, n, 7.);
        assert!((area(&preencher(&s)) - area_certa).abs() < 0.01, "{n:?}: {}", area(&preencher(&s)));
    }
}

#[test]
fn furo_fica_vazado_na_tampa_e_na_hachura() {
    // caixa 40 x 40 com um oco interno 20 x 20 passante na altura do corte: 1600 - 400 = 1200
    let (p, i) = junta(caixa(Vec3::ZERO, Vec3::new(40., 40., 20.)), caixa(Vec3::new(10., 10., 0.), Vec3::new(30., 30., 20.)));
    let s = segmentos(&p, &i, Vec3::Z, 7.);
    assert!((area(&preencher(&s)) - 1200.).abs() < 0.01);
    let (u, v) = base(Vec3::Z);
    let uv = |q: Vec3| Vec2::new(q.dot(u), q.dot(v));
    assert!(contem(&s, uv(Vec3::new(5., 5., 7.))));
    assert!(!contem(&s, uv(Vec3::new(20., 20., 7.))), "dentro do furo não é material");
    let h = hachura(&s, 45., 2.);
    assert!(!h.is_empty());
    assert!(h.iter().all(|[a, b]| contem(&s, a.lerp(*b, 0.5))), "traço de hachura fora do material");
}

#[test]
fn medida_gruda_no_canto_e_no_contorno() {
    let (p, i) = caixa(Vec3::ZERO, Vec3::new(80., 40., 20.));
    let s = segmentos(&p, &i, Vec3::Z, 7.);
    let (u, v) = base(Vec3::Z);
    let uv = |x: f32, y: f32| Vec2::new(Vec3::new(x, y, 0.).dot(u), Vec3::new(x, y, 0.).dot(v));
    let a = encaixar(&s, uv(0.8, 0.5), 2.);
    let b = encaixar(&s, uv(79.4, 39.5), 2.);
    // diagonal de 80 x 40 = 89,443
    assert!((a.distance(b) - 80f32.hypot(40.)).abs() < 0.01, "{}", a.distance(b));
    // no meio de um lado gruda na borda, não no canto
    assert!(encaixar(&s, uv(30., 0.6), 2.).distance(uv(30., 0.)) < 0.01);
    assert_eq!(encaixar(&s, uv(30., 20.), 2.), uv(30., 20.));
}

#[test]
fn plano_posicao_e_inversao() {
    let lim = (Vec3::ZERO, Vec3::new(80., 40., 20.));
    let mut c = Corte3d { ligado: true, ..Default::default() };
    assert_eq!(c.plano(Some(lim)), Some([0., 0., 1., 10.]));
    c.pos = Some(500.);
    assert_eq!(c.plano(Some(lim)).unwrap()[3], 20., "posição presa ao modelo");
    c.pos = Some(5.);
    c.inverte = true;
    let p = c.plano(Some(lim)).unwrap();
    assert_eq!([p[2], p[3]], [-1., -5.]);
    c.ligado = false;
    assert_eq!(c.plano(Some(lim)), None);
}

#[test]
fn mascara_esconde_o_cortado_e_a_tampa_barra_o_raio() {
    let (p, i) = caixa(Vec3::ZERO, Vec3::new(80., 40., 20.));
    let (secoes, faces, linhas) = tampar(&[Corpo { id: Id(1), cor: [120, 140, 160], posicoes: &p, indices: &i }], [0., 0., 1., 10.], &[], 90., [20, 20, 20], [250, 250, 250]);
    assert!((secoes[0].area - 3200.).abs() < 0.1);
    assert!(!faces.is_empty() && !linhas.is_empty());
    assert!(faces.iter().all(|v| v.pos[2] < 10. && v.pos[2] > 9.98), "a tampa fica no lado visível");
    publicar(Some(Mascara { planos: vec![[0., 0., 1., 10.]], quarto: false, livres: vec![1], tampas: vec![(0, secoes[0].segs.clone())] }));
    assert!(escondido(0, Vec3::new(1., 1., 15.)) && !escondido(0, Vec3::new(1., 1., 5.)));
    assert!(!escondido(1, Vec3::new(1., 1., 15.)), "peça que não corta");
    publicar_livres(&[Id(2)]);
    assert!(nao_corta(Id(2)) && !nao_corta(Id(1)), "vale antes e independente da máscara do quadro");
    publicar_livres(&[]);
    // de cima, o raio para na tampa; fora dela ou de baixo, não
    let t = barreira(Vec3::new(5., 5., 110.), -Vec3::Z);
    assert!((t - 100.).abs() < 0.2, "{t}");
    assert_eq!(barreira(Vec3::new(500., 5., 110.), -Vec3::Z), f32::MAX);
    assert_eq!(barreira(Vec3::new(5., 5., -50.), Vec3::Z), f32::MAX);
    publicar(None);
    assert!(!escondido(0, Vec3::new(1., 1., 15.)));
}

#[test]
fn hachura_contrasta_em_todos_os_temas() {
    for t in crate::theme::builtin() {
        for peca in [[150u8, 160, 175], [220, 60, 50], [40, 40, 45], [245, 245, 245]] {
            let campo = if t.dark { [20, 22, 28] } else { [250, 250, 252] };
            let texto = if t.dark { [225, 228, 235] } else { [25, 28, 35] };
            let (fundo, tinta) = cores(peca, texto, campo);
            assert!(contraste(fundo, tinta) >= 3., "{}: {peca:?} {}", t.name, contraste(fundo, tinta));
        }
    }
}

#[test]
fn o_corte_vai_e_volta_no_arquivo_e_arquivo_antigo_abre_sem_ele() {
    let antiga = r#"{"name":"V","target":[0,0,0],"yaw":0,"pitch":0,"dist":10,"ortho":false}"#;
    let mut v: fenkra_core::NamedView = serde_json::from_str(antiga).unwrap();
    assert_eq!(v.corte, None);
    assert!(!serde_json::to_string(&v).unwrap().contains("corte"));
    let lim = (Vec3::ZERO, Vec3::new(80., 40., 20.));
    let c = Corte3d { ligado: true, normal: Vec3::X, pos: Some(30.), inverte: true, nao_cortam: vec![Id(7)], ..Default::default() };
    v.corte = c.salvo(Some(lim));
    let v: fenkra_core::NamedView = serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap();
    let mut d = Corte3d::default();
    d.restaurar(v.corte.as_ref());
    assert_eq!(d.plano(Some(lim)), c.plano(Some(lim)));
    assert_eq!(d.nao_cortam, vec![Id(7)]);
    d.restaurar(None);
    assert!(!d.ligado);
}

/// Peça e montagem de verdade: a malha do kernel fecha os laços e a área bate com o kernel.
#[test]
fn secao_da_montagem_de_placas_soma_as_duas() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = fenkra_solidos::example_document();
    let r = fenkra_solidos::recompute(&d);
    let m = &r.bodies[0].mesh;
    let (lo, hi) = fenkra_montagem::lod::caixa_de(m).unwrap();
    let z = (lo[2] + hi[2]) / 2.;
    let s = segmentos(&m.positions, &m.indices, Vec3::Z, z);
    let a = area(&preencher(&s));
    let caixa = (hi[0] - lo[0]) * (hi[1] - lo[1]);
    assert!(a > 0. && a < caixa + 0.5, "{a} na caixa {caixa}");
    // todo ponto da seção tem grau par: laços fechados
    let chave = |p: Vec2| ((p.x * 100.).round() as i64, (p.y * 100.).round() as i64);
    let mut grau = std::collections::HashMap::new();
    s.iter().flatten().for_each(|p| *grau.entry(chave(*p)).or_insert(0) += 1);
    assert!(grau.values().all(|g| g % 2 == 0), "seção aberta");
    // duas cópias afastadas em X: a área dobra
    let deslocada: Vec<f32> = m.positions.chunks(3).flat_map(|p| [p[0] + 500., p[1], p[2]]).collect();
    let corpos = [Corpo { id: Id(1), cor: [1, 2, 3], posicoes: &m.positions, indices: &m.indices }, Corpo { id: Id(2), cor: [1, 2, 3], posicoes: &deslocada, indices: &m.indices }];
    let (secoes, ..) = tampar(&corpos, [0., 0., 1., z], &[], 600., [0, 0, 0], [255, 255, 255]);
    assert_eq!(secoes.len(), 2);
    assert!((secoes[0].area - secoes[1].area).abs() < a * 0.01);
}
