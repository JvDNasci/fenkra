// SPDX-License-Identifier: LGPL-2.1-or-later
//! B631: verificação dos cordões contra contas à mão.
//!
//! * o pórtico em L de `estrutura_soldada_carga`: base nos oito sentidos e solda do braço;
//! * placa de topo e cantoneira soldadas num perfil I, com a linha do cordão somada à mão;
//! * equilíbrio do grupo, giro do modelo inteiro, cordão intermitente, contorno aberto;
//! * o que não dá para verificar volta com o motivo.

use fenkra_core::*;
use fenkra_solidos::ligacoes::criar;
use fenkra_solidos::st_portico_doc::CasoPortico;
use fenkra_solidos::st_verifica_solda::*;
use fenkra_solidos::weld_beads;

type V = [f64; 3];
const F: f64 = 2000.;

fn s(x: &str) -> String {
    x.into()
}
fn norma(a: V) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn cruz(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn perto(a: f64, b: f64, tol: f64, que: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1e-9), "{que}: {a} contra {b}");
}

/// Giro usado para levar o modelo inteiro a uma posição qualquer (matriz por linhas) e um deslocamento.
#[derive(Clone, Copy)]
struct Giro([V; 3], V);
const PARADO: Giro = Giro([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], [0.; 3]);

impl Giro {
    fn novo(graus: V, d: V) -> Giro {
        let mut m = PARADO.0;
        for (e, g) in graus.iter().enumerate() {
            let (s, c) = g.to_radians().sin_cos();
            let (i, j) = ((e + 1) % 3, (e + 2) % 3);
            let (a, b) = (m[i], m[j]);
            for k in 0..3 {
                m[i][k] = c * a[k] - s * b[k];
                m[j][k] = s * a[k] + c * b[k];
            }
        }
        Giro(m, d)
    }
    fn v(&self, p: V) -> V {
        [0, 1, 2].map(|i| (0..3).map(|k| self.0[i][k] * p[k]).sum::<f64>())
    }
    fn p(&self, p: V) -> V {
        let q = self.v(p);
        [q[0] + self.1[0], q[1] + self.1[1], q[2] + self.1[2]]
    }
}

fn membro(d: &mut Document, a: V, b: V, kind: SectionKind, dims: &[&str], recuo: &str, giro: &str) -> Id {
    let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
    d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: s("Perfil"),
        designation: dims.join("x"),
        kind,
        dims: dims.iter().map(|x| s(x)).collect(),
        anchor: 0,
        angle: s(giro),
        off_x: s("0"),
        off_y: s("0"),
        ext1: s(recuo),
        ext2: s("0"),
        corner: CornerMode::Nenhum,
        gap: s("0"),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }))
}

fn soldar(d: &mut Document, a: &[V], b: V, muda: impl Fn(&mut StructWeld)) -> Id {
    let mut w = StructWeld::novo("5");
    for p in a {
        w.adicionar(*p, None);
    }
    w.picking_b = true;
    w.adicionar(b, None);
    muda(&mut w);
    d.add_feature(FeatureKind::StructWeld(w))
}

/// O L: pilar 60x60x4 com chapa de base, braço 50x50x4 no eixo z = 350 até x = 300.
fn estrutura(g: Giro) -> (Document, Id, Id) {
    let mut d = Document::new("L soldado");
    let p = |x: V| g.p(x);
    // a seção gira com o modelo: o ângulo que leva o lado dela à direção de antes, girada
    let alinhar = |d: &mut Document, id: Id, x0: V| {
        let alvo = g.v(x0);
        for sinal in [1., -1.] {
            let f = &fenkra_solidos::st_frames::member_frames(d, id)[0];
            let ponto = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            if ponto(f.x, alvo) > 1. - 1e-9 {
                return;
            }
            let falta = (sinal * ponto(cruz(f.x, alvo), f.z)).atan2(ponto(f.x, alvo)).to_degrees();
            if let Some(FeatureKind::StructMember(m)) = d.feature_mut(id).map(|f| &mut f.kind) {
                m.angle = format!("{:.12}", m.angle.parse::<f64>().unwrap() + falta);
            }
        }
        let f = &fenkra_solidos::st_frames::member_frames(d, id)[0];
        assert!((0..3).all(|k| (f.x[k] - alvo[k]).abs() < 1e-6), "{:?} {alvo:?}", f.x);
    };
    let a = membro(&mut d, p([0.; 3]), p([0., 0., 400.]), SectionKind::TuboQuadrado, &["60", "4"], "0", "0");
    let b = membro(&mut d, p([0., 0., 350.]), p([300., 0., 350.]), SectionKind::TuboQuadrado, &["50", "4"], "-30", "0");
    alinhar(&mut d, a, [1., 0., 0.]);
    alinhar(&mut d, b, [0., 1., 0.]);
    d.add_feature(FeatureKind::StructPlate(StructPlate::nova(p([0.; 3]), "16", "50")));
    // com o modelo girado a seção gira em volta do eixo: a face é achada pelo referencial da barra
    let faces = |d: &Document, i: usize, t: f64| -> Vec<V> {
        let id = d.features[i].id;
        let f = &fenkra_solidos::st_frames::member_frames(d, id)[0];
        let c = [0, 1, 2].map(|k| f.start[k] + f.z[k] * t);
        [(f.x, f.w), (f.y, f.h)].iter().flat_map(|(e, l)| [1., -1.].map(|s| [0, 1, 2].map(|k| c[k] + e[k] * s * l / 2.))).collect()
    };
    let (pilar, braco) = (faces(&d, 0, 200.), faces(&d, 1, 150.));
    let s1 = soldar(&mut d, &pilar, p([60., 0., 0.]), |_| {});
    let s2 = soldar(&mut d, &braco, p([30., 0., 200.]), |_| {});
    (d, s1, s2)
}

fn carregar(d: &mut Document, base: V, ponta: V, f: V) {
    let mut c = CasoPortico::default();
    c.por_apoio(base, Some([true; 6]));
    c.por_carga(ponta, [f[0], f[1], f[2], 0., 0., 0.]);
    c.gravar(d);
}

fn casos() -> Vec<(&'static str, V, f64)> {
    let (d, t) = (F / 2f64.sqrt(), F / 3f64.sqrt());
    // o último número é o aproveitamento da base já medido à mão em `cordao_da_base_em_equilibrio_com_a_carga`
    vec![
        ("+X", [F, 0., 0.], 21.4),
        ("-X", [-F, 0., 0.], 21.4),
        ("+Y", [0., F, 0.], 25.5),
        ("-Y", [0., -F, 0.], 25.5),
        ("+Z", [0., 0., F], 19.6),
        ("-Z", [0., 0., -F], 19.6),
        ("X+Y", [d, d, 0.], 31.6),
        ("X+Y-Z", [t, t, -t], 36.7),
    ]
}

fn uma(v: &[SoldaVerificada], id: Id) -> SoldaVerificada {
    let l: Vec<_> = v.iter().filter(|s| s.feature == id).collect();
    assert_eq!(l.len(), 1, "{l:?}");
    l[0].clone()
}

/// Pior N/mm num quadrado de lado `lado` normal a X, com força `f` e momento `m` no centro.
fn quadrado_normal_a_x(lado: f64, f: V, m: V) -> f64 {
    let (lw, ix) = (4. * lado, 2. * lado * (lado / 2.) * (lado / 2.) + lado.powi(3) / 6.);
    let mut pior = 0f64;
    for (y, z) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
        let (y, z) = (y * lado / 2., z * lado / 2.);
        let q = [f[0] / lw + m[1] * z / ix - m[2] * y / ix, f[1] / lw - m[0] * z / (2. * ix), f[2] / lw + m[0] * y / (2. * ix)];
        pior = pior.max(norma(q));
    }
    pior
}

#[test]
fn l_soldado_nos_oito_sentidos() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d0, s1, s2) = estrutura(PARADO);
    println!("caso | base N/mm | base % | braço N/mm | braço à mão | braço %");
    for (nome, f, ref_base) in casos() {
        let mut d = d0.clone();
        carregar(&mut d, [0.; 3], [300., 0., 350.], f);
        let v = verificar_documento(&d, &Opcoes::default());
        let (a, b) = (uma(&v, s1), uma(&v, s2));
        assert_eq!((&a.estado, &b.estado), (&Estado::Verificada, &Estado::Verificada), "{a:?} {b:?}");
        perto(100. * a.aproveitamento.unwrap(), ref_base, 0.003, &format!("{nome} base"));
        // o que a base faz no pilar é o oposto da carga, e o momento é o do braço de alavanca
        let m = cruz([300., 0., 350.], f);
        for k in 0..3 {
            assert!((a.forca[k] + f[k]).abs() < 1e-3 * F, "{nome} {:?}", a.forca);
            assert!((a.momento[k] + m[k]).abs() < 1e-3 * F * 300., "{nome} {:?} {m:?}", a.momento);
        }
        // braço: contorno de 50 na face do pilar (x = 30), alavanca de 270 mm
        let mao = quadrado_normal_a_x(50., f, cruz([270., 0., 0.], f));
        perto(b.q, mao, 1e-3, &format!("{nome} braço"));
        perto(b.comprimento, 200., 1e-4, "cordão do braço");
        // a face de 60 × 4 que recebe o braço de 50 é conferida; a solda na chapa de base não tem parede
        let parede = b.parede.as_ref().expect("parede do pilar");
        assert!(parede.aproveitamento.is_some() && parede.falta.is_none(), "{parede:?}");
        assert!(a.parede.is_none(), "{:?}", a.parede);
        println!("{nome} | {:.1} | {:.1} | {:.1} | {mao:.1} | {:.1}", a.q, 100. * a.aproveitamento.unwrap(), b.q, 100. * b.aproveitamento.unwrap());
        // a perna necessária leva o aproveitamento a 100 %
        perto(a.perna_necessaria.unwrap(), 5. * a.aproveitamento.unwrap(), 1e-9, "perna");
        perto(a.espessura.unwrap(), 4., 0.03, "espessura do tubo");
    }
}

#[test]
fn girar_o_modelo_inteiro_nao_muda_o_resultado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let f = casos()[7].1;
    let mut antes: Option<[f64; 8]> = None;
    for g in [PARADO, Giro::novo([25., 0., 0.], [0.; 3]), Giro::novo([0., 0., 90.], [500., -200., 30.]), Giro::novo([33., -47., 71.], [120., 340., -560.])] {
        let (mut d, s1, s2) = estrutura(g);
        carregar(&mut d, g.p([0.; 3]), g.p([300., 0., 350.]), g.v(f));
        let v = verificar_documento(&d, &Opcoes::default());
        let (a, b) = (uma(&v, s1), uma(&v, s2));
        let r = [a.n, a.v, a.t, a.m, norma(b.forca), norma(b.momento), a.aproveitamento.expect("base"), b.aproveitamento.expect("braço")];
        println!("{r:?} base {:?} braço {:?}", a.aproveitamento, b.aproveitamento);
        match antes {
            None => antes = Some(r),
            Some(x) => (0..8).for_each(|k| perto(r[k], x[k], 1e-3, "esforço girado")),
        }
        let total: f64 = weld_beads(&d).iter().map(|b| b.comprimento_soldado()).sum();
        println!("cordão {total:.2}");
    }
}

/// Giro em volta do eixo do pilar e quartos de volta: aí a seção gira junto e tudo tem de bater.
#[test]
fn quartos_de_volta_batem_por_inteiro() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let f = casos()[7].1;
    let mut antes: Option<(f64, f64)> = None;
    for g in [PARADO, Giro::novo([0., 0., 90.], [10., 20., 30.]), Giro::novo([90., 0., 0.], [0.; 3]), Giro::novo([0., 90., 180.], [-40., 0., 7.])] {
        let (mut d, s1, s2) = estrutura(g);
        carregar(&mut d, g.p([0.; 3]), g.p([300., 0., 350.]), g.v(f));
        let v = verificar_documento(&d, &Opcoes::default());
        let r = (uma(&v, s1).aproveitamento.expect("base"), uma(&v, s2).aproveitamento.expect("braço"));
        match antes {
            None => antes = Some(r),
            Some(x) => {
                perto(r.0, x.0, 1e-3, "base girada");
                perto(r.1, x.1, 1e-3, "braço girado");
            }
        }
    }
}

#[test]
fn grupo_devolve_o_esforco() {
    // contorno aberto, em dois planos, com pernas diferentes: sem simetria nenhuma
    let l = |a: V, b: V, perna: f64| Linha { a, b, perna };
    let g = vec![l([0., 0., 0.], [0., 60., 0.], 5.), l([0., 60., 0.], [40., 60., 0.], 3.), l([40., 60., 0.], [40., 60., 90.], 6.), l([-20., 10., 15.], [5., 30., 70.], 4.)];
    let (f, m) = ([1200., -3400., 560.], [9.1e4, -3.3e4, 1.7e5]);
    let x = dividir(&g, f, m).unwrap();
    let (sf, sm) = x.soma(&g);
    for k in 0..3 {
        assert!((sf[k] - f[k]).abs() < 1e-6 * norma(f), "{sf:?}");
        assert!((sm[k] - m[k]).abs() < 1e-6 * norma(m), "{sm:?}");
    }
    // U aberto no plano: centro a b²/(2b+d) da alma, como no livro
    let (b, d) = (50., 100.);
    let u = [l([0., 0., 0.], [b, 0., 0.], 5.), l([0., 0., 0.], [0., d, 0.], 5.), l([0., d, 0.], [b, d, 0.], 5.)];
    let c = centro(&u).unwrap();
    perto(c[0], b * b / (2. * b + d), 1e-9, "centro do U");
    let t = 1e6;
    let y = dividir(&u, [0.; 3], [0., 0., t]).unwrap();
    // Ip da linha: (8b³ + 6bd² + d³)/12 − b⁴/(2b + d)
    let ip = (8. * b.powi(3) + 6. * b * d * d + d.powi(3)) / 12. - b.powi(4) / (2. * b + d);
    let r = ((b - c[0]).powi(2) + (d / 2.).powi(2)).sqrt();
    perto(norma(y.em([b, d, 0.], 5.)), t * r / ip, 1e-9, "torção do U");
    // reta só: aguenta força e flexão, não giro em volta dela
    let so = [l([0.; 3], [0., 80., 0.], 5.)];
    assert!(dividir(&so, [100., 0., 0.], [0., 0., 1e4]).is_ok());
    assert!(dividir(&so, [100., 0., 0.], [0., 1e4, 0.]).is_err());
}

const W200: [&str; 4] = ["200", "100", "4.3", "5.2"];
/// pilar de mesa larga: a cantoneira de 76 de cada lado da alma cabe nela
const W250: [&str; 4] = ["250", "250", "9", "14"];

/// Pilar e viga W200, com carga `P` para baixo na ponta da viga, e a ligação do tipo pedido.
fn com_ligacao(tipo: TipoLigacao, p: f64, pilar: &[&str; 4]) -> (Document, Id, Id) {
    for giro in ["0", "90"] {
        let mut d = Document::new("portico");
        let pilar = membro(&mut d, [0.; 3], [0., 0., 2000.], SectionKind::PerfilI, pilar, "0", giro);
        let viga = membro(&mut d, [0., 0., 1500.], [1500., 0., 1500.], SectionKind::PerfilI, &W200, "0", "0");
        let ponta = |membro| PontaRef { membro, trecho: 0, fim: false };
        let mut l = Ligacao::nova(tipo, ponta(viga), Some(ponta(pilar)));
        l.fixacao = Fixacao::Soldado;
        if let Ok(id) = criar(&mut d, l) {
            carregar(&mut d, [0.; 3], [1500., 0., 1500.], [0., 0., -p]);
            return (d, id, viga);
        }
    }
    panic!("a ligação não saiu");
}

#[test]
fn placa_de_topo_contra_a_mao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let p = 5000.;
    let (d, id, _) = com_ligacao(TipoLigacao::PlacaDeTopo, p, &W250);
    let v: Vec<_> = verificar_documento(&d, &Opcoes::default()).into_iter().filter(|s| s.feature == id).collect();
    v.iter().for_each(|s| println!("{} {:?} {:?} {}", s.pecas.join(" × "), s.estado, s.avisos, s.conta));
    assert_eq!(v.len(), 2, "viga na placa e placa no pilar");
    // contorno do I, somado à mão: mesas por fora, pontas, mesas por dentro e alma
    let (h, b, tw, tf) = (200f64, 100f64, 4.3f64, 5.2f64);
    let (dentro, hw) = ((b - tw) / 2., h - 2. * tf);
    let lw = 2. * b + 4. * tf + 4. * dentro + 2. * hw;
    let ix = 2. * b * (h / 2.).powi(2) + 4. * (tf * ((h - tf) / 2.).powi(2) + tf.powi(3) / 12.) + 4. * dentro * (hw / 2.).powi(2) + 2. * hw.powi(3) / 12.;
    let viga = v.iter().find(|s| (s.comprimento - lw).abs() < 0.5).expect("contorno da viga");
    let m = p * (1500. - 125. - 12.5);
    let q = ((m * h / 2. / ix).powi(2) + (p / lw).powi(2)).sqrt();
    println!("à mão: L {lw:.1} mm, Ix {ix:.0}, M {m:.0}, q {q:.2} N/mm");
    perto(viga.q, q, 2e-3, "placa de topo");
    // a placa leva o mesmo cortante e o momento até a face do pilar
    let placa = v.iter().find(|s| !std::ptr::eq(*s, viga)).unwrap();
    let alt = placa.comprimento / 2.;
    let m = p * 1375.;
    let q = ((m * (alt / 2.) / (2. * alt.powi(3) / 12.)).powi(2) + (p / (2. * alt)).powi(2)).sqrt();
    perto(placa.q, q, 2e-3, "placa no pilar");
}

#[test]
fn cantoneira_contra_a_mao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let p = 400.;
    let (d, id, _) = com_ligacao(TipoLigacao::Cantoneira, p, &W250);
    let v: Vec<_> = verificar_documento(&d, &Opcoes::default()).into_iter().filter(|s| s.feature == id).collect();
    v.iter().for_each(|s| println!("{} {:?} {:?} {}", s.pecas.join(" × "), s.estado, s.avisos, s.conta));
    // dois cordões por cantoneira: um na alma, outro no pilar
    assert_eq!(v.len(), 4);
    for s in &v {
        let alt = s.comprimento;
        // na alma o cordão fica a 76,2 mm da face do pilar (x = 125); no pilar, na própria face
        let na_alma = (s.centro[0] - 201.2).abs() < 0.1;
        assert!(na_alma || (s.centro[0] - 125.).abs() < 0.1, "{:?}", s.centro);
        let m = p * (1500. - s.centro[0]);
        let q = ((m * (alt / 2.) / (2. * alt.powi(3) / 12.)).powi(2) + (p / (2. * alt)).powi(2)).sqrt();
        perto(s.q, q, 2e-3, "cantoneira");
    }
}

/// Num pilar de mesa mais estreita que as cantoneiras, o cordão do pilar fica no ar: sai não verificado.
#[test]
fn cantoneira_mais_larga_que_a_mesa_nao_passa_calada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, id, _) = com_ligacao(TipoLigacao::Cantoneira, 400., &W200);
    let v: Vec<_> = verificar_documento(&d, &Opcoes::default()).into_iter().filter(|s| s.feature == id).collect();
    assert_eq!(v.iter().filter(|s| matches!(&s.estado, Estado::NaoVerificada(m) if m.contains("fora das peças"))).count(), 2, "{v:?}");
    assert_eq!(resumo_do_comando(&v, id), "não verificada");
}

/// Com a ponta da viga articulada, só o cortante da reação e a excentricidade até o eixo do pilar
/// chegam à cantoneira.
#[test]
fn ponta_articulada_alivia_a_cantoneira() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, id, viga) = com_ligacao(TipoLigacao::Cantoneira, 4000., &W250);
    let mut c = CasoPortico::ler(&d);
    c.por_apoio([1500., 0., 1500.], Some([true, true, true, true, false, false]));
    c.por_carga([1500., 0., 1500.], [0.; 6]);
    c.por_q((viga, 0), [0., 0., -8.]);
    c.por_articulacao((viga, 0), false, true);
    c.gravar(&mut d);
    let r = 8. * 1500. / 2.;
    for s in verificar_documento(&d, &Opcoes::default()).iter().filter(|s| s.feature == id) {
        let (alt, x) = (s.comprimento, s.centro[0]);
        // reação R no eixo do pilar; no corte em x: V = R − qx, M = Rx − qx²/2
        let (v, m) = (r - 8. * x, r * x - 4. * x * x);
        let q = ((m * (alt / 2.) / (alt.powi(3) / 6.)).powi(2) + (v / (2. * alt)).powi(2)).sqrt();
        perto(s.q, q, 5e-3, "cantoneira articulada");
        println!("{} {:.1} N/mm {:?}", s.pecas[1], s.q, s.aproveitamento);
    }
}

#[test]
fn intermitente_conta_so_o_que_foi_soldado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, s1, _) = estrutura(PARADO);
    if let Some(FeatureKind::StructWeld(w)) = d.feature_mut(s1).map(|f| &mut f.kind) {
        w.pattern = BeadPattern::ComprimentoEVao;
        w.seg_len = s("40");
        w.spacing = s("20");
    }
    carregar(&mut d, [0.; 3], [300., 0., 350.], [0., 0., -F]);
    let a = uma(&verificar_documento(&d, &Opcoes::default()), s1);
    perto(a.comprimento, 160., 1e-3, "soldado");
    assert!(a.aproveitamento.unwrap() > 0.196 * 1.3, "{a:?}");
    // e o que resta continua em equilíbrio com a carga
    let g: Vec<Linha> = a.linhas.iter().map(|l| Linha { a: l[0], b: l[1], perna: 5. }).collect();
    let (f, m) = dividir(&g, a.forca, a.momento).unwrap().soma(&g);
    for k in 0..3 {
        assert!((f[k] - a.forca[k]).abs() < 1e-6 * F && (m[k] - a.momento[k]).abs() < 1e-3 * F, "{f:?} {m:?}");
    }
}

fn motivo(x: &SoldaVerificada) -> &str {
    match &x.estado {
        Estado::NaoVerificada(m) => m,
        e => panic!("deveria sair não verificada: {e:?}"),
    }
}

#[test]
fn o_que_nao_da_para_verificar_diz_por_que() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let op = Opcoes::default();
    let (d0, s1, s2) = estrutura(PARADO);
    // sem apoio nem carga
    let v = verificar_documento(&d0, &op);
    assert_eq!(v.len(), 2);
    assert!(v.iter().all(|x| motivo(x).contains("sem apoio")), "{v:?}");
    let mut d = d0.clone();
    CasoPortico { apoios: vec![([0.; 3], [true; 6])], ..Default::default() }.gravar(&mut d);
    assert!(verificar_documento(&d, &op).iter().all(|x| motivo(x).contains("sem carga")));
    // apoio na outra ponta: a base fica solta no modelo
    let mut d = d0.clone();
    carregar(&mut d, [0., 0., 400.], [300., 0., 350.], [0., 0., -F]);
    let v = verificar_documento(&d, &op);
    assert!(motivo(&uma(&v, s1)).contains("solta"), "{v:?}");
    assert_eq!(uma(&v, s2).estado, Estado::Verificada);
    // linha do braço que começa na face do pilar: não chega ao nó
    let mut d = Document::new("t");
    membro(&mut d, [0.; 3], [0., 0., 400.], SectionKind::TuboQuadrado, &["60", "4"], "0", "0");
    membro(&mut d, [30., 0., 350.], [300., 0., 350.], SectionKind::TuboQuadrado, &["50", "4"], "0", "0");
    let id = soldar(&mut d, &[[150., 25., 350.], [150., -25., 350.], [150., 0., 375.], [150., 0., 325.]], [30., 0., 200.], |_| {});
    let mut c = CasoPortico::default();
    c.por_apoio([0.; 3], Some([true; 6]));
    c.por_apoio([300., 0., 350.], Some([true; 6]));
    c.por_carga([30., 0., 350.], [0., 0., -F, 0., 0., 0.]);
    c.gravar(&mut d);
    let v = verificar_documento(&d, &op);
    assert!(motivo(&uma(&v, id)).contains("não chega"), "{v:?}");
    // seção que o pórtico não calcula
    let mut d = d0.clone();
    membro(&mut d, [0., 0., 400.], [0., 300., 400.], SectionKind::Cantoneira, &["50", "50", "5"], "0", "0");
    carregar(&mut d, [0.; 3], [300., 0., 350.], [0., 0., -F]);
    assert!(verificar_documento(&d, &op).iter().all(|x| motivo(x).contains("ainda não entra")));
    // barra solta, sem caminho até o apoio: só a solda dela fica de fora
    let mut d = d0.clone();
    membro(&mut d, [900., 0., 0.], [900., 0., 400.], SectionKind::TuboQuadrado, &["60", "4"], "0", "0");
    d.add_feature(FeatureKind::StructPlate(StructPlate::nova([900., 0., 0.], "16", "50")));
    let ilha = soldar(&mut d, &[[930., 0., 200.], [870., 0., 200.]], [960., 0., 0.], |_| {});
    carregar(&mut d, [0.; 3], [300., 0., 350.], [0., 0., -F]);
    let v = verificar_documento(&d, &op);
    assert!(motivo(&uma(&v, ilha)).contains("caminho até um apoio"), "{v:?}");
    assert!(uma(&v, s1).aproveitamento.is_some());
    // comando de solda sem cordão
    let mut d = d0.clone();
    let perdida = soldar(&mut d, &[[150., 25., 350.]], [80., 0., -8.], |_| {});
    carregar(&mut d, [0.; 3], [300., 0., 350.], [0., 0., -F]);
    let v = verificar_documento(&d, &op);
    assert_eq!(v.len(), 3);
    assert!(motivo(&uma(&v, perdida)).contains("sem cordão"), "{v:?}");
    let t = memorial(&v, &op);
    assert!(t.contains("NÃO VERIFICADA") && t.contains(AVISO) && t.contains("perna necessária"), "{t}");
}
