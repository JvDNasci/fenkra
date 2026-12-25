// SPDX-License-Identifier: LGPL-2.1-or-later
//! B628: ligações prontas. Quantidades, posições dos furos, comprimento dos parafusos e massa
//! conferidos à mão; troca de perfil refaz a ligação.

use fenkra_core::*;
use fenkra_solidos::ligacoes::{criar, juntas_com_ligacao, pontas, projetar};
use fenkra_solidos::{cut_list, recompute, structural_groups, structural_members, weld_beads, Status, StructItem};

fn s(x: &str) -> String {
    x.to_string()
}

fn linha(d: &mut Document, a: [f64; 3], b: [f64; 3]) -> CurveRef {
    CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: "0".into(), end: "0".into() }))
}

fn membro(d: &mut Document, a: [f64; 3], b: [f64; 3], kind: SectionKind, dims: &[&str], giro: &str) -> Id {
    let l = linha(d, a, b);
    d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: s("Perfil"),
        designation: s("p"),
        kind,
        dims: dims.iter().map(|d| s(d)).collect(),
        anchor: 0,
        angle: s(giro),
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
    }))
}

const W200: [&str; 4] = ["200", "100", "4.3", "5.2"];
const W250: [&str; 4] = ["251", "101", "4.8", "5.3"];

fn ponta(membro: Id, fim: bool) -> PontaRef {
    PontaRef { membro, trecho: 0, fim }
}

/// Quantos sólidos de cada nome há nas listas.
fn quantos(d: &Document, comeco: &str) -> usize {
    structural_members(d).iter().filter(|m| m.name.starts_with(comeco)).count()
}

fn volume_de(d: &Document, nome: &str) -> Vec<f64> {
    structural_members(d).iter().filter(|m| m.name == nome).map(|m| m.shape.mass().volume).collect()
}

fn sem_erro(d: &Document, id: Id) {
    let r = recompute(d);
    assert!(matches!(r.status[&id], Status::Ok | Status::Warning(_)), "{:?}", r.status[&id]);
}

fn limpo(d: &Document, id: Id) {
    let r = recompute(d);
    assert_eq!(r.status[&id], Status::Ok, "{:?}", r.status[&id]);
}

fn trocar_perfil(d: &mut Document, id: Id, dims: &[&str]) {
    if let Some(FeatureKind::StructMember(m)) = d.feature_mut(id).map(|f| &mut f.kind) {
        m.dims = dims.iter().map(|d| s(d)).collect();
    }
}

#[test]
fn placa_de_base_com_quatro_chumbadores() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("base");
    let pilar = membro(&mut d, [0., 0., 0.], [0., 0., 1000.], SectionKind::PerfilI, &W200, "0");
    let l = criar(&mut d, Ligacao::nova(TipoLigacao::PlacaDeBase, ponta(pilar, false), None)).unwrap();
    limpo(&d, l);
    // M20: borda 40; folga 40 + 37/2 + 8 = 66,5 → chapa 100 + 133 → 240 por 200 + 133 → 340, t = 16
    // comprimento: 400 embutidos (20·d) + 16 + arruela 3 + porca 18 + 2·2,5 = 442 → 450
    let chapa = volume_de(&d, "Placa de base");
    let v = 240. * 340. * 16. - 4. * std::f64::consts::PI * 13. * 13. * 16.;
    assert!(chapa.len() == 1 && (chapa[0] - v).abs() < 1., "{chapa:?} contra {v}");
    // 9,98 kg de aço
    assert!((chapa[0] * 7850e-9 - 9.98).abs() < 0.01);
    assert_eq!(quantos(&d, "Chumbador M20 x 450"), 4);
    assert_eq!(quantos(&d, "Arruela ISO 7089 M20"), 4);
    assert_eq!(quantos(&d, "Porca ISO 4032 M20"), 4);
    // 130 no sentido da altura do perfil (200) e 80 no da mesa (100): a caixa da chapa (340 × 240) diz qual é qual
    let r = recompute(&d);
    let m = &r.bodies[0].mesh.positions;
    let larg = |k: usize| m.iter().skip(k).step_by(3).fold([f32::MAX, f32::MIN], |a, x| [a[0].min(*x), a[1].max(*x)]);
    let (lx, ly) = (larg(0), larg(1));
    let (dx, dy) = if lx[1] - lx[0] > ly[1] - ly[0] { (130., 80.) } else { (80., 130.) };
    for m in structural_members(&d).iter().filter(|m| m.name.starts_with("Chumbador")) {
        assert!((m.frame.origin[0].abs() - dx).abs() < 1e-6 && (m.frame.origin[1].abs() - dy).abs() < 1e-6, "{:?}", m.frame.origin);
    }
    let cordoes = weld_beads(&d);
    assert_eq!(cordoes.len(), 1);
    assert_eq!(cordoes[0].perna, 3.);
    // contorno do I: 2·100 + 4·5,2 + 4·(100 − 4,3)/2 + 2·(200 − 10,4) = 791,4
    assert!((cordoes[0].caminhos[0].comprimento - 791.4).abs() < 0.01, "{}", cordoes[0].caminhos[0].comprimento);
    assert_eq!(juntas_com_ligacao(&d), vec![(l, ponta(pilar, false), None)]);

    // trocar o perfil refaz a chapa e os furos: W250 → 240 × 390
    trocar_perfil(&mut d, pilar, &W250);
    limpo(&d, l);
    let v = 240. * 390. * 16. - 4. * std::f64::consts::PI * 13. * 13. * 16.;
    assert!((volume_de(&d, "Placa de base")[0] - v).abs() < 1.);
}

#[test]
fn placa_de_base_com_nervuras_e_esforco() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("base");
    let pilar = membro(&mut d, [0., 0., 0.], [0., 0., 1000.], SectionKind::PerfilI, &W200, "0");
    let mut lig = Ligacao::nova(TipoLigacao::PlacaDeBase, ponta(pilar, false), None);
    lig.nervuras = true;
    lig.largura = s("300");
    lig.altura = s("400");
    lig.n = s("200");
    lig.m = s("20");
    let r = projetar(&d, &lig).unwrap();
    assert!(r.utilizacao.is_some_and(|u| u > 0.) && r.contas.iter().any(|c| c.contains("Pré-dimensionamento")), "{r:?}");
    let l = criar(&mut d, lig).unwrap();
    sem_erro(&d, l);
    assert_eq!(quantos(&d, "Nervura"), 4);
}

/// A emenda de viga com oito parafusos: duas placas de topo.
#[test]
fn emenda_por_placas_de_topo_com_oito_parafusos() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("emenda");
    let a = membro(&mut d, [0., 0., 0.], [1000., 0., 0.], SectionKind::PerfilI, &W200, "0");
    let b = membro(&mut d, [1000., 0., 0.], [2000., 0., 0.], SectionKind::PerfilI, &W200, "0");
    let mut lig = Ligacao::nova(TipoLigacao::PlacaDeTopo, ponta(a, true), Some(ponta(b, false)));
    lig.v = s("60");
    lig.m = s("15");
    let l = criar(&mut d, lig).unwrap();
    sem_erro(&d, l);
    // M16, chapa 12,5; pega 25; L ≥ 25 + 2·3 + 14,8 + 2·2 = 49,8 → 50
    assert_eq!(quantos(&d, "Parafuso ISO 4017 M16 x 50"), 8);
    assert_eq!(quantos(&d, "Arruela ISO 7089 M16"), 16);
    assert_eq!(quantos(&d, "Porca ISO 4032 M16"), 8);
    assert_eq!(quantos(&d, "Placa de topo"), 2);
    // cada viga recua a espessura da placa
    let corte = cut_list(&d);
    assert!(corte.iter().all(|r| (r.length - 987.5).abs() < 0.05) && corte.iter().map(|r| r.count).sum::<usize>() == 2, "{corte:?}");
    // quantidades iguais na lista agrupada
    let grupos = structural_groups(&d);
    let n: usize = grupos.iter().filter(|g| g.name.starts_with("Parafuso")).map(|g| g.members.len()).sum();
    assert_eq!(n, 8);
    assert!(grupos.iter().filter(|g| g.signature.kind == StructItem::Weld).count() >= 1);

    // perfil maior: parafuso M20 e chapa mais grossa
    trocar_perfil(&mut d, a, &W250);
    trocar_perfil(&mut d, b, &W250);
    sem_erro(&d, l);
    assert_eq!(quantos(&d, "Parafuso ISO 4017 M16"), 0);
    // M20 (d2 37, h 3, porca 18, P 2,5), chapa 16: 32 + 6 + 18 + 5 = 61 → 65
    assert_eq!(quantos(&d, "Parafuso ISO 4017 M20 x 65"), 8);
}

#[test]
fn emenda_por_chapas_de_alma_e_mesas() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("emenda");
    let a = membro(&mut d, [0., 0., 0.], [1000., 0., 0.], SectionKind::PerfilI, &W200, "0");
    let b = membro(&mut d, [1000., 0., 0.], [2000., 0., 0.], SectionKind::PerfilI, &W200, "0");
    let l = criar(&mut d, Ligacao::nova(TipoLigacao::Emenda, ponta(a, true), Some(ponta(b, false)))).unwrap();
    sem_erro(&d, l);
    // alma: 3 linhas × 1 coluna por lado = 6, pega 4,3 + 2·6,3 = 16,9 → 45
    assert_eq!(quantos(&d, "Parafuso ISO 4017 M16 x 45"), 6);
    // mesas: 2 × 4 = 8, pega 6,3 + 5,2 = 11,5 → 40
    assert_eq!(quantos(&d, "Parafuso ISO 4017 M16 x 40"), 8);
    assert_eq!(quantos(&d, "Chapa de emenda da alma"), 2);
    assert_eq!(quantos(&d, "Chapa de emenda da mesa"), 2);
}

#[test]
fn placa_de_topo_e_cantoneira_no_pilar() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    for tipo in [TipoLigacao::PlacaDeTopo, TipoLigacao::Cantoneira] {
        let mut d = Document::new("portico");
        // o giro do pilar que põe a mesa de frente para a viga em +X
        let (mut feito, mut erros) = (false, vec![]);
        for giro in ["0", "90"] {
            d = Document::new("portico");
            let pilar = membro(&mut d, [0., 0., 0.], [0., 0., 2000.], SectionKind::PerfilI, &W200, giro);
            let viga = membro(&mut d, [0., 0., 1500.], [1500., 0., 1500.], SectionKind::PerfilI, &W200, "0");
            match criar(&mut d, Ligacao::nova(tipo, ponta(viga, false), Some(ponta(pilar, false)))) {
                Ok(l) => {
                    sem_erro(&d, l);
                    feito = true;
                    break;
                }
                Err(e) => erros.push(e),
            }
        }
        assert!(feito, "{erros:?}");
        // a viga sai da face do pilar (x = 100) com a folga: 12,5 da placa ou 10 da cantoneira
        let folga = if tipo == TipoLigacao::PlacaDeTopo { 12.5 } else { 10. };
        let esperado = 1500. - 100. - folga;
        assert!(cut_list(&d).iter().any(|r| (r.length - esperado).abs() < 0.05), "{tipo:?} {:?}", cut_list(&d));
        assert!(quantos(&d, "Parafuso") >= 4);
    }
}

#[test]
fn porta_com_duas_dobradicas() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("porta");
    let batente = membro(&mut d, [0., 0., 0.], [0., 0., 2100.], SectionKind::TuboQuadrado, &["40", "2"], "0");
    let folha = membro(&mut d, [46., 0., 0.], [46., 0., 2100.], SectionKind::TuboQuadrado, &["40", "2"], "0");
    let nova = |pos: &str, fx| {
        let mut l = Ligacao::nova(TipoLigacao::Dobradica, ponta(batente, false), Some(ponta(folha, false)));
        l.posicao = s(pos);
        l.fixacao = fx;
        l
    };
    let a = criar(&mut d, nova("300", Fixacao::Parafusado)).unwrap();
    let b = criar(&mut d, nova("1800", Fixacao::Soldado)).unwrap();
    limpo(&d, a);
    limpo(&d, b);
    // 3 parafusos M6 por folha; pega 3 + 40 = 43 → 43 + 3,2 + 5,2 + 2 = 53,4 → 55
    assert_eq!(quantos(&d, "Parafuso ISO 4017 M6 x 55"), 6);
    assert_eq!(quantos(&d, "Pino da dobradiça"), 2);
    assert_eq!(quantos(&d, "Folha fixa"), 2);
    assert_eq!(quantos(&d, "Folha móvel"), 2);
    let cordoes = weld_beads(&d);
    assert!(cordoes.iter().all(|c| c.feature == b));
    assert_eq!(cordoes.iter().map(|c| c.caminhos.len()).sum::<usize>(), 2);
    assert!(!pontas(&d).is_empty());
    // ida e volta do arquivo
    let lido: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    limpo(&lido, a);
}

/// Posições (|y|, |z|) dos parafusos, em ordem crescente, num tubo ao longo de X.
fn parafusos_na_secao(d: &Document) -> Vec<[f64; 2]> {
    structural_members(d)
        .iter()
        .filter(|m| m.name.starts_with("Parafuso"))
        .map(|m| {
            let (a, b) = (m.frame.origin[1].abs(), m.frame.origin[2].abs());
            [a.min(b), a.max(b)]
        })
        .collect()
}

/// Emenda de tubo: placas de topo com os parafusos por fora da seção.
#[test]
fn emenda_de_tubo_usa_placas_de_topo_com_parafusos_por_fora() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("emenda tubo");
    let dims = ["100", "4"];
    let a = membro(&mut d, [0., 0., 0.], [1000., 0., 0.], SectionKind::TuboQuadrado, &dims, "0");
    let b = membro(&mut d, [1000., 0., 0.], [2000., 0., 0.], SectionKind::TuboQuadrado, &dims, "0");
    let l = criar(&mut d, Ligacao::nova(TipoLigacao::Emenda, ponta(a, true), Some(ponta(b, false)))).unwrap();
    limpo(&d, l);
    // h = 100 → M12, chapa 9,5; parede 4 → filete 3; colunas em 100 + 2·(3 + 24/2 + 2) = 134 → 135
    // altura: ±max(50 − 25, 2,7·12/2) = ±25; pega 19 → L ≥ 19 + 5 + 10,8 + 3,5 = 38,3 → 40
    assert_eq!(quantos(&d, "Placa de topo"), 2);
    assert_eq!(quantos(&d, "Parafuso ISO 4017 M12 x 40"), 4);
    let p = parafusos_na_secao(&d);
    assert!(p.len() == 4 && p.iter().all(|q| (q[0] - 25.).abs() < 1e-6 && (q[1] - 67.5).abs() < 1e-6), "{p:?}");
    // placa 185 x 120 x 9,5 com 4 furos de 13,5
    let v = 185. * 120. * 9.5 - 4. * std::f64::consts::PI * 6.75 * 6.75 * 9.5;
    for x in volume_de(&d, "Placa de topo") {
        assert!((x - v).abs() < 1., "{x} contra {v}");
    }
    // cada tubo recua a espessura da sua placa
    assert!(cut_list(&d).iter().all(|r| (r.length - 990.5).abs() < 0.05), "{:?}", cut_list(&d));
}

/// Placa de topo de tubo contra um pilar: parafusos fora do tubo, e recusa quando a face não dá.
#[test]
fn placa_de_topo_em_tubo_nao_poe_parafuso_dentro() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let caso = |pilar: &[&str; 4], giro: &str| {
        let mut d = Document::new("tubo no pilar");
        let p = membro(&mut d, [0., 0., 0.], [0., 0., 2000.], SectionKind::PerfilI, pilar, giro);
        let viga = membro(&mut d, [0., 0., 1500.], [1500., 0., 1500.], SectionKind::TuboQuadrado, &["100", "4"], "0");
        let r = criar(&mut d, Ligacao::nova(TipoLigacao::PlacaDeTopo, ponta(viga, false), Some(ponta(p, false))));
        (d, r)
    };
    let largo = ["250", "250", "9", "14"];
    let (giro, d, l) = ["0", "90"].iter().find_map(|g| match caso(&largo, g) { (d, Ok(l)) => Some((*g, d, l)), _ => None }).expect("uma das faces é a mesa");
    limpo(&d, l);
    let ys: Vec<f64> = structural_members(&d).iter().filter(|m| m.name.starts_with("Parafuso")).map(|m| m.frame.origin[1].abs()).collect();
    assert!(ys.len() == 4 && ys.iter().all(|y| (y - 67.5).abs() < 1e-6 || (y - 25.).abs() < 1e-6), "{ys:?}");
    // mesa de 100 mm: os parafusos por fora pedem 135 + 2,5·12 = 165
    let erro = caso(&W200, giro).1.unwrap_err();
    assert!(erro.contains("165"), "{erro}");
}

/// Placa soldada: o filete contra o pilar segue a mínima da peça mais fina daquela junta.
#[test]
fn perna_de_cada_junta_segue_a_peca_mais_fina_dela() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("perna");
    let pilar = membro(&mut d, [0., 0., 0.], [0., 0., 2000.], SectionKind::PerfilI, &["250", "250", "9", "14"], "0");
    let viga = membro(&mut d, [0., 0., 1500.], [1500., 0., 1500.], SectionKind::PerfilI, &W200, "0");
    let mut lig = Ligacao::nova(TipoLigacao::PlacaDeTopo, ponta(viga, false), Some(ponta(pilar, false)));
    lig.fixacao = Fixacao::Soldado;
    let l = criar(&mut d, lig).unwrap();
    limpo(&d, l);
    // viga de parede 5,2 na placa de 12,5 → 3; placa de 12,5 no pilar de mesa 14 → 5
    let mut pernas: Vec<f64> = weld_beads(&d).iter().map(|c| c.perna).collect();
    pernas.sort_by(f64::total_cmp);
    assert_eq!(pernas, vec![3., 5.]);
}

/// Cantoneira mais larga que a mesa do pilar: avisa a medida que serve.
#[test]
fn cantoneira_larga_demais_diz_a_face_que_pede() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let caso = |giro: &str, fixacao| {
        let mut d = Document::new("cantoneira");
        let p = membro(&mut d, [0., 0., 0.], [0., 0., 2000.], SectionKind::PerfilI, &W200, giro);
        let viga = membro(&mut d, [0., 0., 1500.], [1500., 0., 1500.], SectionKind::PerfilI, &W200, "0");
        let mut lig = Ligacao::nova(TipoLigacao::Cantoneira, ponta(viga, false), Some(ponta(p, false)));
        lig.fixacao = fixacao;
        let r = criar(&mut d, lig);
        (d, r)
    };
    // parafusada, o furo só cai no material quando a face é a mesa
    let giro = ["0", "90"].into_iter().find(|g| caso(g, Fixacao::Parafusado).1.is_ok()).expect("uma das faces é a mesa");
    let (d, l) = caso(giro, Fixacao::Soldado);
    // 2·(4,3/2 + 76,2 + 3) = 162,7 → 163 mm, contra a mesa de 100
    let status = format!("{:?}", recompute(&d).status[&l.unwrap()]);
    assert!(status.contains("163 mm") && status.contains("100 mm"), "{status}");
}
