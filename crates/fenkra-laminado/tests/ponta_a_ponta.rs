// SPDX-License-Identifier: LGPL-2.1-or-later
//! Aceite do B622: [0/45/−45/90]s sobre superfície curva com reforço local.

use fenkra_laminado::{ccx, livro, material, zonas::Camada, zonas::ErroPlano, Contorno, Entrada, ErroLam, Material, Molde, Simetria, V3};
use std::f64::consts::PI;

/// Setor de cilindro de eixo X, raio 100, comprimento 200 e 120° de abertura, normal para fora.
fn cilindro() -> Molde {
    let (n, mut p, mut q, mut t) = (16u32, vec![], vec![], vec![]);
    for j in 0..=n {
        let a: f64 = (0.5 - j as f64 / n as f64) * PI * 2. / 3.;
        for x in [0., 200.] {
            p.push([x, 100. * a.sin(), 100. * a.cos()]);
            q.push([0., a.sin(), a.cos()]);
        }
    }
    for j in 0..n {
        let i = 2 * j;
        t.push([i, i + 3, i + 1]);
        t.push([i, i + 2, i + 3]);
    }
    Molde::novo(&p, &q, &t, false).unwrap()
}

fn camada(nome: &str, angulo: f64, contorno: Option<usize>) -> Camada {
    Camada { nome: nome.into(), material: 0, angulo, contorno }
}

/// Material de conta: 0,2 mm e 1,5 g/cm³, ou 300 g/m².
fn entrada() -> Entrada {
    let m = Material { nome: "Conta".into(), espessura: 0.2, densidade: 1.5, ..material::de_fabrica(0) };
    let reforco = Contorno { origem: [100., 0., 200.], x: [1., 0., 0.], y: [0., 1., 0.], lacos: vec![vec![[-40., -50.], [40., -50.], [40., 50.], [-40., 50.]]] };
    Entrada {
        molde: cilindro(),
        eixo: [1., 0., 0.],
        materiais: vec![m],
        contornos: vec![reforco],
        camadas: vec![camada("C1", 0., None), camada("C2", 45., None), camada("C3", -45., None), camada("C4", 90., None), camada("R1", 0., Some(0))],
        simetria: Simetria::Espelhada,
        ..Default::default()
    }
}

/// À mão. Molde: 100·(2π/3)·200 = 41887,90 mm². Reforço de 80 × 100 visto de cima: em cima do cilindro o
/// lado de 100 vira 2·100·asen(0,5) = 104,72, então 80·104,72 = 8377,58 mm².
/// Espessura: 8 × 0,2 = 1,6 mm fora e 10 × 0,2 = 2,0 mm no reforço.
/// Massa: 418,8790 cm² × 0,16 cm × 1,5 = 100,531 g da pele, mais 83,7758 × 0,04 × 1,5 = 5,0265 g do reforço.
#[test]
fn quase_isotropico_com_reforco_na_curva() {
    let e = entrada();
    let r = e.calcular(&|| false).unwrap();
    assert_eq!(r.pilha.len(), 10);
    assert_eq!(r.zonas.len(), 2);
    let (pele, ref_) = (&r.zonas[0], &r.zonas[1]);
    assert!((pele.espessura - 1.6).abs() < 1e-12 && (ref_.espessura - 2.0).abs() < 1e-12);
    assert!((ref_.area / 8377.58 - 1.).abs() < 1e-3, "{}", ref_.area);
    assert!((r.area / 41_887.90 - 1.).abs() < 5e-4, "{}", r.area);
    assert!((r.massa / 105.557 - 1.).abs() < 1e-3, "{}", r.massa);
    assert!((r.camadas[4].massa / 5.0265 - 1.).abs() < 1e-3);
    assert!((r.camadas.iter().map(|c| c.massa).sum::<f64>() - r.massa).abs() < 1e-9 * r.massa);
    // fora do reforço a pilha é simétrica, balanceada e quase isotrópica
    assert!(pele.avisos.is_empty() && pele.rigidez.sem_empeno() && ref_.rigidez.sem_empeno());
    let q = pele.rigidez.equivalente().unwrap();
    assert!((q.ex / q.ey - 1.).abs() < 1e-9);
    // o reforço põe fibra a 0°: a rigidez em x sobe mais que em y
    let q = ref_.rigidez.equivalente().unwrap();
    assert!(q.ex > 1.2 * q.ey);

    // cada camada abre na mesa com a mesma área, sem cisalhar
    for (c, x) in e.camadas.iter().zip(&r.camadas) {
        assert_eq!(x.vezes, 2);
        assert!(x.plano.is_ok(), "{}: {:?}", c.nome, x.plano.as_ref().err());
        assert!((x.area_plana / x.area - 1.).abs() < 2e-3, "{}: {} e {}", c.nome, x.area_plana, x.area);
        assert!(x.cisalhamento < 0.5, "{}: {}", c.nome, x.cisalhamento);
    }
}

/// O DXF de cada camada volta pelo leitor com o contorno fechado e a área da conta.
#[test]
fn dxf_de_cada_camada_fecha_e_tem_a_area() {
    let e = entrada();
    let r = e.calcular(&|| false).unwrap();
    let id = |x: &str| x.to_string();
    for i in 0..e.camadas.len() {
        let d = fenkra_dxf::ler(livro::dxf(&e, &r, i, &id).unwrap().as_bytes()).unwrap();
        assert_eq!(d.unidade, fenkra_dxf::Unidade::Milimetro);
        let cortes: Vec<Vec<[f64; 2]>> = d
            .itens
            .iter()
            .filter(|x| x.camada == "CONTORNO")
            .map(|x| match &x.entidade {
                fenkra_dxf::Entidade::Polilinha { vertices, fechada: true } => vertices.iter().map(|v| v.p).collect(),
                o => panic!("{o:?}"),
            })
            .collect();
        assert_eq!(cortes.len(), 1);
        assert!((fenkra_laminado::acomoda::area_plana(&cortes) / r.camadas[i].area - 1.).abs() < 3e-3);
        assert!(d.itens.iter().any(|x| matches!(&x.entidade, fenkra_dxf::Entidade::Texto { texto, .. } if texto.contains(&e.camadas[i].nome))));
    }
}

#[test]
fn livro_em_tabela_e_pagina() {
    let mut e = entrada();
    e.camadas[1].nome = "=soma(A1);<b>".into();
    let r = e.calcular(&|| false).unwrap();
    let (id, cont) = (|x: &str| x.to_string(), |c: Option<usize>| if c.is_some() { "Reforço".to_string() } else { "Inteiro".to_string() });
    let t = livro::csv(&e, &r, &cont, &id);
    let linhas: Vec<&str> = t.lines().collect();
    assert_eq!(linhas.len(), 11);
    assert!(linhas[1].starts_with("1;C1;Conta;0;Inteiro;0,2;418,"), "{}", linhas[1]);
    assert!(linhas[2].contains("\"'=soma(A1);<b>\""), "{}", linhas[2]);
    assert!(linhas[5].contains("Reforço") && linhas[6].contains("Reforço"));
    let p = livro::pagina("Casco & cia", &e, &r, &cont, &id);
    assert!(p.contains("Casco &amp; cia") && !p.contains("<b>") && !p.contains("<script"));
    assert_eq!(p.matches("<figure>").count(), 5);
    assert!(p.contains("[0/45/-45/90/0]s"));
    // para olhar: FENKRA_LAM_SAIDA=<pasta> grava a página, a tabela e os DXF
    if let Ok(pasta) = std::env::var("FENKRA_LAM_SAIDA") {
        std::fs::write(format!("{pasta}/livro.html"), p).unwrap();
        std::fs::write(format!("{pasta}/livro.csv"), t).unwrap();
        for i in 0..5 {
            std::fs::write(format!("{pasta}/camada{}.dxf", i + 1), livro::dxf(&e, &r, i, &id).unwrap()).unwrap();
        }
    }
}

#[test]
fn entradas_ruins_dizem_o_que_falta() {
    let e = entrada();
    let com = |f: &dyn Fn(&mut Entrada)| {
        let mut x = e.clone();
        f(&mut x);
        x.calcular(&|| false)
    };
    assert_eq!(com(&|x| x.camadas.clear()).err(), Some(ErroLam::SemCamadas));
    assert!(matches!(com(&|x| x.materiais[0].e1 = 0.).err(), Some(ErroLam::Material(n, _)) if n == "Conta"));
    assert_eq!(com(&|x| x.camadas[0].material = 9).err(), Some(ErroLam::Indice));
    assert_eq!(e.calcular(&|| true).err(), Some(ErroLam::Cancelado));
    // contorno ao lado do molde: a camada fica sem área e diz por quê; o resto sai
    let r = com(&|x| x.contornos[0].origem = [900., 0., 0.]).unwrap();
    assert_eq!((r.zonas.len(), r.camadas[4].area), (1, 0.));
    assert_eq!(r.camadas[4].plano, Err(ErroPlano::ForaDoMolde));
}

/// Tensões: N = 100 N/mm em x numa pele de 1,6 mm. O equilíbrio pede Σ σx·t = 100 na pilha; nas de 0°,
/// σ1 = E1·εx aproximadamente, com εx = N/(Ex·h).
#[test]
fn conferir_reparte_a_carga() {
    let e = entrada();
    let r = e.calcular(&|| false).unwrap();
    let c = e.conferir(&r, 0, [100., 0., 0.], [0.; 3]).unwrap();
    assert_eq!(c.len(), 8);
    let ex = r.zonas[0].rigidez.equivalente().unwrap().ex;
    let eps = 100. / (ex * 1.6);
    assert!((c[0].tensao[0] / (e.materiais[0].e1 * eps) - 1.).abs() < 0.02, "{} {}", c[0].tensao[0], e.materiais[0].e1 * eps);
    // σx de cada camada de volta nas direções do laminado
    let soma: f64 = r.zonas[0]
        .camadas
        .iter()
        .zip(&c)
        .map(|(i, k)| {
            let (s, co) = e.camadas[r.pilha[*i].base].angulo.to_radians().sin_cos();
            (co * co * k.tensao[0] + s * s * k.tensao[1] - 2. * s * co * k.tensao[2]) * 0.2
        })
        .sum();
    assert!((soma - 100.).abs() < 1e-6, "{soma}");
}

/// Superfície de sela: não abre sem deformar, e o relatório acusa.
#[test]
fn dupla_curvatura_acusa_cisalhamento() {
    let (n, mut p, mut q, mut t) = (24u32, vec![], vec![], vec![]);
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (200. * (i as f64 / n as f64 - 0.5), 200. * (j as f64 / n as f64 - 0.5));
            p.push([x, y, (x * x - y * y) / 250.]);
            let v: V3 = [-2. * x / 250., 2. * y / 250., 1.];
            let l = (v[0] * v[0] + v[1] * v[1] + 1.).sqrt();
            q.push(v.map(|k| k / l));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            t.push([a, a + 1, a + n + 2]);
            t.push([a, a + n + 2, a + n + 1]);
        }
    }
    let mut e = entrada();
    e.molde = Molde::novo(&p, &q, &t, false).unwrap();
    e.contornos.clear();
    e.camadas = vec![camada("C1", 45., None), camada("C2", 0., None)];
    let r = e.calcular(&|| false).unwrap();
    for c in &r.camadas {
        assert!(c.cisalhamento > 5., "{}", c.cisalhamento);
        assert!(c.plano.is_ok(), "{:?}", c.plano.as_ref().err());
        // fio que não estica cobre menos área quando fecha: o corte na mesa é maior que a área no molde
        assert!(c.area_plana > 1.005 * c.area, "{} {}", c.area_plana, c.area);
    }
}

/// B200: a pele tem 8 camadas de 0,2 e o reforço 10; no alto do cilindro a normal é Z, então 0° = X com
/// a segunda direção em Y, e 45° = (0,707; 0,707; 0).
#[test]
fn secao_do_calculix_tem_uma_pilha_por_zona() {
    let mut e = entrada();
    // a laminação começa no alto. A semente automática é o ponto da malha mais perto do centro da
    // superfície e cai ao lado dele, onde a normal já não é Z
    e.semente = Some([100., 0., 100.]);
    let r = e.calcular(&|| false).unwrap();
    let s = ccx::secoes(&e, &r).unwrap();
    assert_eq!(s.matches("*MATERIAL").count(), 1);
    assert_eq!(s.matches("*ORIENTATION").count(), 4);
    let secoes: Vec<&str> = s.split("*SHELL SECTION, ").skip(1).collect();
    assert_eq!(secoes.len(), 2);
    assert!(secoes[0].starts_with("ELSET=ZONA1, COMPOSITE, OFFSET=-0.5"));
    let camadas = |t: &str| t.lines().filter(|l| l.starts_with("0.2,,MAT1,OR")).count();
    assert_eq!((camadas(secoes[0]), camadas(secoes[1])), (8, 10));
    // 1,5 g/cm³ = 1,5e-9 t/mm³
    assert!(s.contains("*DENSITY\n1.5000e-9"), "{s}");
    let linha = s.split("NAME=OR2, SYSTEM=RECTANGULAR\n").nth(1).unwrap().lines().next().unwrap();
    let v: Vec<f64> = linha.split(',').map(|x| x.parse().unwrap()).collect();
    for (a, b) in v.iter().zip([0.707_107, 0.707_107, 0., -0.707_107, 0.707_107, 0.]) {
        assert!((a - b).abs() < 1e-3, "{linha}");
    }
}
