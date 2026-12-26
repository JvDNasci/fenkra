// SPDX-License-Identifier: LGPL-2.1-or-later
//! B150: seção do perfil quadrado de alumínio extrudado com uma ranhura em T em cada face.
//!
//! Cada ranhura abre com a largura da abertura, atravessa o lábio e alarga para a largura interna; daí o
//! fundo fecha a 45° até a profundidade. Com as paredes a 45°, a diagonal que liga o canto ao miolo tem
//! espessura constante, `√2·(lado/2 − lábio − largura interna/2)`. O miolo leva um furo central.
//!
//! As medidas de fábrica são **sugestões editáveis**: cada fabricante tem a sua extrusão (cantos
//! arredondados, alívios, câmaras) e nenhuma tabela foi conferida em duas fontes.

use fenkra_kernel::{Loop2, Seg2};

pub(crate) const COTAS: [&str; 6] = ["lado", "abertura", "lábio", "largura interna", "profundidade", "furo central"];

pub(crate) const TAMANHOS: [(&str, &[f64]); 4] = [
    ("20x20 ranhura 6", &[20., 6., 1.8, 11., 6., 4.2]),
    ("30x30 ranhura 8", &[30., 8., 2.5, 16., 9., 6.]),
    ("40x40 ranhura 8", &[40., 8., 4.5, 20., 12., 6.8]),
    ("45x45 ranhura 10", &[45., 10., 4.5, 20., 14., 7.]),
];

/// Laços da seção centrada na origem: o contorno com as quatro ranhuras e o furo central.
pub(crate) fn secao(d: &[f64]) -> Result<Vec<Loop2>, String> {
    let (a, w, e, b, p, furo) = (d[0], d[1], d[2], d[3], d[4], d[5]);
    let m = a / 2.;
    // meia largura do fundo, depois das paredes a 45°
    let fundo = b / 2. - (p - e);
    if w >= b {
        return Err("perfil com ranhura T: a largura interna precisa ser maior que a abertura".into());
    }
    if p <= e || fundo <= 1e-6 {
        return Err("perfil com ranhura T: a profundidade fica entre o lábio e o lábio mais metade da largura interna".into());
    }
    if m - e - b / 2. <= 1e-6 {
        return Err("perfil com ranhura T: as ranhuras vizinhas se encontram; diminua a largura interna ou o lábio".into());
    }
    if furo / 2. >= m - p {
        return Err("perfil com ranhura T: o furo central encosta no fundo da ranhura; diminua o furo ou a profundidade".into());
    }
    // a ranhura da face de baixo, da esquerda para a direita; as outras são giros de 90°
    let ranhura = [[-w / 2., -m], [-w / 2., -m + e], [-b / 2., -m + e], [-fundo, -m + p], [fundo, -m + p], [b / 2., -m + e], [w / 2., -m + e], [w / 2., -m]];
    let mut pts: Vec<[f64; 2]> = vec![];
    for q in 0..4 {
        let giro = |c: [f64; 2]| (0..q).fold(c, |c, _| [-c[1], c[0]]);
        pts.push(giro([-m, -m]));
        pts.extend(ranhura.map(giro));
    }
    let n = pts.len();
    Ok(vec![(0..n).map(|i| Seg2::Line(pts[i], pts[(i + 1) % n])).collect(), vec![Seg2::Circle([0., 0.], furo / 2.)]])
}

/// Onde cada cota fica no desenho da seção, na ordem de `COTAS`.
pub(crate) fn marcas(d: &[f64]) -> [([f64; 2], [f64; 2]); 6] {
    let (m, w, e, b, p, furo) = (d[0] / 2., d[1], d[2], d[3], d[4], d[5]);
    // no meio do lábio da face direita
    let y = (w + b) / 4.;
    [([-m, m], [m, m]), ([-w / 2., m], [w / 2., m]), ([m - e, y], [m, y]), ([-b / 2., m - e], [b / 2., m - e]), ([m - p, 0.], [m, 0.]), ([-furo / 2., 0.], [furo / 2., 0.])]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{recompute, structural, Status};
    use fenkra_core::*;
    use std::f64::consts::PI;

    /// 40 x 40, à mão: cada ranhura tira 8 x 4,5 da abertura e um trapézio de 20 para 5 com 7,5 de altura,
    /// 36 + 93,75 = 129,75. Área = 1600 − 4·129,75 − π·3,4² = 1044,683 mm²; em 500 mm, 522341 mm³.
    #[test]
    fn barra_de_500_tem_o_volume_da_secao() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let s = |x: &str| x.to_string();
        let mut d = Document::new("bancada");
        let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0.; 3]), b: PointRef::Fixed([0., 0., 500.]), start: s("0"), end: s("0") }));
        let id = d.add_feature(FeatureKind::StructMember(StructMember {
            paths: vec![l],
            family: s("Alumínio com ranhura T"),
            designation: s("40x40 ranhura 8"),
            kind: SectionKind::PerfilRanhurado,
            dims: ["40", "8", "4.5", "20", "12", "6.8"].map(s).to_vec(),
            anchor: 0,
            angle: s("0"),
            off_x: s("0"),
            off_y: s("0"),
            ext1: s("0"),
            ext2: s("0"),
            corner: CornerMode::Nenhum,
            gap: s("0"),
            joints: vec![],
            material: String::new(),
            mirror: false,
            tube_bend: None,
            fit: Default::default(),
        }));
        let r = recompute(&d);
        assert_eq!(r.status[&id], Status::Ok);
        let v: f64 = r.bodies.iter().map(|b| b.mass.volume).sum();
        let esperado = (1600. - 519. - PI * 3.4 * 3.4) * 500.;
        assert!((v - esperado).abs() < 1e-5 * esperado, "{v}, esperado {esperado}");
        let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(volta.features, d.features);
    }

    #[test]
    fn medida_impossivel_diz_o_que_mudar() {
        let erro = |d: [f64; 6]| structural::section(SectionKind::PerfilRanhurado, &d).unwrap_err();
        assert!(erro([40., 20., 4.5, 20., 12., 6.8]).contains("abertura"));
        assert!(erro([40., 8., 4.5, 20., 15., 6.8]).contains("profundidade"));
        assert!(erro([40., 8., 4.5, 32., 12., 6.8]).contains("se encontram"));
        assert!(erro([40., 8., 4.5, 20., 12., 16.]).contains("furo central"));
    }
}
