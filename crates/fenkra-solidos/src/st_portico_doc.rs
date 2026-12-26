// SPDX-License-Identifier: LGPL-2.1-or-later
//! B114: apoios e cargas do pórtico guardados na peça, e a análise do documento inteiro.
//!
//! O modelo de barras nasce dos membros retos (`st_portico::modelo_da_estrutura`); o que falta para
//! analisar é dizer onde a estrutura se apoia e o que pesa nela. Isso fica nas propriedades
//! personalizadas da peça, para viajar com o arquivo sem mudar o formato:
//!
//! * `Pórtico · apoios`: `x,y,z=ux uy uz rx ry rz` com 1 nos graus presos, um nó por item, `;` entre
//!   itens. O nó é achado pela posição (a menos de 0,5 mm), então sobrevive a recálculos que não
//!   mexem na geometria.
//! * `Pórtico · cargas nos`: `x,y,z=Fx,Fy,Fz,Mx,My,Mz` (N e N·mm, no global).
//! * `Pórtico · cargas barras`: `<comando>:<linha>=qx,qy,qz` (N/mm, no global), aplicada em todos os
//!   trechos daquela linha.
//! * `Pórtico · articulações`: `<comando>:<linha>:<0 início, 1 fim>`, as pontas de barra com os giros de
//!   flexão livres (B631). Sem a propriedade tudo é rígido, como nos arquivos de antes.
//!   A emenda pronta só pela alma (ligação sem as chapas de mesa) também articula as duas pontas que
//!   ela une: tratá-la como viga contínua daria resultado contra a segurança.
//! * `Pórtico · peso próprio`: `1` liga o peso da barra (área × densidade do material × g, para −Z).
//!
//! Unidades: N, mm, MPa (o aço da análise é E = 200 GPa, G = 77 GPa).

use crate::st_portico::{modelo_da_estrutura, Portico, Resultado, Sistema};
use fenkra_core::{Document, Id};

const APOIOS: &str = "Pórtico · apoios";
const CARGAS_NOS: &str = "Pórtico · cargas nos";
const CARGAS_BARRAS: &str = "Pórtico · cargas barras";
const ARTICULADAS: &str = "Pórtico · articulações";
const PESO: &str = "Pórtico · peso próprio";
/// aceleração da gravidade (m/s²)
pub const G: f64 = 9.80665;

/// Apoios e cargas do pórtico.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CasoPortico {
    pub apoios: Vec<([f64; 3], [bool; 6])>,
    pub cargas_nos: Vec<([f64; 3], [f64; 6])>,
    pub cargas_barras: Vec<((Id, usize), [f64; 3])>,
    pub peso_proprio: bool,
    /// pontas articuladas: (comando, linha) e se é o fim da linha
    pub articuladas: Vec<((Id, usize), bool)>,
}

fn nums(t: &str) -> Vec<f64> {
    t.split(',').map(|x| x.trim().parse::<f64>().unwrap_or(0.)).map(|x| if x.is_finite() { x } else { 0. }).collect()
}

fn ponto(t: &str) -> Option<[f64; 3]> {
    let v = nums(t);
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

fn itens(t: &str) -> impl Iterator<Item = (&str, &str)> {
    t.split(';').filter_map(|x| x.split_once('='))
}

fn fmt(v: &[f64]) -> String {
    v.iter().map(|x| format!("{x}")).collect::<Vec<_>>().join(",")
}

impl CasoPortico {
    pub fn ler(doc: &Document) -> CasoPortico {
        let prop = |k: &str| doc.props.custom.iter().find(|(c, _)| c == k).map(|(_, v)| v.as_str()).unwrap_or("");
        let mut c = CasoPortico { peso_proprio: prop(PESO).trim() == "1", ..Default::default() };
        for (p, g) in itens(prop(APOIOS)) {
            let Some(p) = ponto(p) else { continue };
            let b: Vec<bool> = g.split_whitespace().map(|x| x == "1").collect();
            if b.len() == 6 {
                c.apoios.push((p, [b[0], b[1], b[2], b[3], b[4], b[5]]));
            }
        }
        for (p, f) in itens(prop(CARGAS_NOS)) {
            let (Some(p), f) = (ponto(p), nums(f)) else { continue };
            if f.len() == 6 {
                c.cargas_nos.push((p, [f[0], f[1], f[2], f[3], f[4], f[5]]));
            }
        }
        for (b, q) in itens(prop(CARGAS_BARRAS)) {
            let Some((id, linha)) = b.split_once(':') else { continue };
            let (Ok(id), Ok(linha), q) = (id.trim().parse::<u64>(), linha.trim().parse::<usize>(), nums(q)) else { continue };
            if q.len() == 3 {
                c.cargas_barras.push(((Id(id), linha), [q[0], q[1], q[2]]));
            }
        }
        for x in prop(ARTICULADAS).split(';') {
            let v: Vec<&str> = x.split(':').map(str::trim).collect();
            if let [id, linha, ponta @ ("0" | "1")] = v[..] {
                if let (Ok(id), Ok(linha)) = (id.parse::<u64>(), linha.parse::<usize>()) {
                    c.por_articulacao((Id(id), linha), ponta == "1", true);
                }
            }
        }
        c
    }

    pub fn gravar(&self, doc: &mut Document) {
        doc.props.custom.retain(|(k, _)| ![APOIOS, CARGAS_NOS, CARGAS_BARRAS, ARTICULADAS, PESO].contains(&k.as_str()));
        let mut put = |k: &str, v: String| {
            if !v.is_empty() {
                doc.props.custom.push((k.to_string(), v));
            }
        };
        put(APOIOS, self.apoios.iter().map(|(p, g)| format!("{}={}", fmt(p), g.iter().map(|&x| if x { "1" } else { "0" }).collect::<Vec<_>>().join(" "))).collect::<Vec<_>>().join(";"));
        put(CARGAS_NOS, self.cargas_nos.iter().map(|(p, f)| format!("{}={}", fmt(p), fmt(f))).collect::<Vec<_>>().join(";"));
        put(CARGAS_BARRAS, self.cargas_barras.iter().map(|((id, l), q)| format!("{}:{}={}", id.0, l, fmt(q))).collect::<Vec<_>>().join(";"));
        put(ARTICULADAS, self.articuladas.iter().map(|((id, l), fim)| format!("{}:{}:{}", id.0, l, u8::from(*fim))).collect::<Vec<_>>().join(";"));
        if self.peso_proprio {
            put(PESO, "1".into());
        }
    }

    /// Apoio do nó (graus presos), se houver.
    pub fn apoio_em(&self, p: [f64; 3]) -> Option<[bool; 6]> {
        self.apoios.iter().find(|(q, _)| crate::geo3d::dist(*q, p) < 0.5).map(|x| x.1)
    }

    pub fn por_apoio(&mut self, p: [f64; 3], g: Option<[bool; 6]>) {
        self.apoios.retain(|(q, _)| crate::geo3d::dist(*q, p) >= 0.5);
        if let Some(g) = g.filter(|g| g.iter().any(|&x| x)) {
            self.apoios.push((p, g));
        }
    }

    pub fn carga_em(&self, p: [f64; 3]) -> [f64; 6] {
        self.cargas_nos.iter().find(|(q, _)| crate::geo3d::dist(*q, p) < 0.5).map(|x| x.1).unwrap_or_default()
    }

    pub fn por_carga(&mut self, p: [f64; 3], f: [f64; 6]) {
        self.cargas_nos.retain(|(q, _)| crate::geo3d::dist(*q, p) >= 0.5);
        if f.iter().any(|x| x.abs() > 0.) {
            self.cargas_nos.push((p, f));
        }
    }

    pub fn articulada(&self, l: (Id, usize), fim: bool) -> bool {
        self.articuladas.contains(&(l, fim))
    }

    pub fn por_articulacao(&mut self, l: (Id, usize), fim: bool, solta: bool) {
        self.articuladas.retain(|x| *x != (l, fim));
        if solta {
            self.articuladas.push((l, fim));
        }
    }

    pub fn q_da_linha(&self, l: (Id, usize)) -> [f64; 3] {
        self.cargas_barras.iter().find(|(k, _)| *k == l).map(|x| x.1).unwrap_or_default()
    }

    pub fn por_q(&mut self, l: (Id, usize), q: [f64; 3]) {
        self.cargas_barras.retain(|(k, _)| *k != l);
        if q.iter().any(|x| x.abs() > 0.) {
            self.cargas_barras.push((l, q));
        }
    }
}

/// O pórtico do documento com os apoios e cargas guardados, e a origem de cada barra.
pub fn portico_do_documento(doc: &Document) -> Result<(Portico, Vec<(Id, usize)>), String> {
    let (mut p, origem) = modelo_da_estrutura(doc)?;
    let caso = CasoPortico::ler(doc);
    for n in &mut p.nos {
        if let Some(g) = caso.apoio_em(n.p) {
            n.apoio = g;
        }
        n.carga = caso.carga_em(n.p);
    }
    for (b, o) in p.barras.iter_mut().zip(&origem) {
        let q = caso.q_da_linha(*o);
        let mut peso = 0.;
        if caso.peso_proprio {
            let material = match doc.feature(o.0).map(|f| &f.kind) {
                Some(fenkra_core::FeatureKind::StructMember(m)) if !m.material.trim().is_empty() => m.material.clone(),
                _ => doc.props.material.clone(),
            };
            // g/cm³ → kg/mm³ é 1e-6
            peso = b.secao.area * fenkra_core::materiais::densidade(&material) * 1e-6 * G;
        }
        b.q = [q[0], q[1], q[2] - peso];
    }
    articular(doc, &mut p, &origem);
    Ok((p, origem))
}

/// Ponta de uma linha de membro: (comando, linha) e se é o fim dela.
pub type PontaDeLinha = ((Id, usize), bool);

/// Emendas prontas do documento: as duas pontas e se só a alma passa o esforço (sem chapas de mesa).
pub fn emendas(doc: &Document) -> Vec<(PontaDeLinha, PontaDeLinha, bool)> {
    doc.active_features()
        .filter_map(|(_, f)| {
            let fenkra_core::FeatureKind::StructLigacao(l) = &f.kind else { return None };
            let b = l.b.filter(|_| l.tipo == fenkra_core::TipoLigacao::Emenda)?;
            let ponta = |r: fenkra_core::PontaRef| ((r.membro, r.trecho as usize), r.fim);
            Some((ponta(l.a), ponta(b), l.sem_mesas))
        })
        .collect()
}

/// Solta no pórtico as pontas articuladas: as guardadas na peça e as das emendas só pela alma.
pub fn articular(doc: &Document, p: &mut Portico, origem: &[(Id, usize)]) {
    let da_alma = emendas(doc).into_iter().filter(|e| e.2).flat_map(|e| [e.0, e.1]);
    // a articulação é da ponta da linha: vale no primeiro ou no último trecho dela
    for (l, fim) in CasoPortico::ler(doc).articuladas.into_iter().chain(da_alma) {
        let k = if fim { origem.iter().rposition(|o| *o == l) } else { origem.iter().position(|o| *o == l) };
        if let Some(k) = k {
            p.barras[k].articulada[usize::from(fim)] = true;
        }
    }
}

/// Analisa o documento: o pórtico, a origem de cada barra e o resultado. Sem apoio é recusado com
/// motivo antes de montar a matriz.
pub fn analisar_documento(doc: &Document) -> Result<(Portico, Vec<(Id, usize)>, Resultado), String> {
    let (p, origem) = portico_do_documento(doc)?;
    if p.nos.iter().all(|n| n.apoio.iter().all(|x| !x)) {
        return Err("sem apoio: marque ao menos um nó como apoio".into());
    }
    let nome = |b: usize| origem.get(b).map(|o| format!("{} (linha {})", doc.name_of(o.0), o.1 + 1)).unwrap_or_default();
    let s = Sistema::montar(&p).map_err(|f| f.texto(&p, nome))?;
    let cargas: Vec<[f64; 6]> = p.nos.iter().map(|n| n.carga).collect();
    let q: Vec<[f64; 3]> = p.barras.iter().map(|b| b.q).collect();
    let r = s.resolver(&cargas, &q)?;
    Ok((p, origem, r))
}

/// Seções de aço (B115) de cada barra, pelas cotas do membro de origem, com o aço `fy` (MPa).
pub fn secoes_aco(doc: &Document, origem: &[(Id, usize)], fy: f64) -> Result<Vec<crate::st_verifica_aco::SecaoAco>, String> {
    use crate::st_verifica_aco as va;
    use fenkra_core::SectionKind::*;
    let vars = doc.eval_params().map_err(|e| e.to_string())?;
    let e = crate::st_portico::E_ACO;
    origem
        .iter()
        .map(|(id, _)| {
            let Some(fenkra_core::FeatureKind::StructMember(m)) = doc.feature(*id).map(|f| &f.kind) else { return Err("barra sem membro de origem".to_string()) };
            let d: Vec<f64> = m.dims.iter().map(|x| fenkra_core::expr::eval_str(x.trim(), &vars).map_err(|e| e.to_string())).collect::<Result<_, _>>()?;
            let g = |i: usize| d.get(i).copied().ok_or_else(|| "cota da seção faltando".to_string());
            Ok(match m.kind {
                TuboRedondo => va::tubo_redondo(g(0)?, g(1)?, e, fy),
                TuboQuadrado => va::tubo_retangular(g(0)?, g(0)?, g(1)?, e, fy),
                TuboRetangular => va::tubo_retangular(g(0)?, g(1)?, g(2)?, e, fy),
                PerfilI => va::perfil_i(g(0)?, g(1)?, g(2)?, g(3)?, e, fy),
                BarraChata => va::barra_chata(g(0)?, g(1)?),
                k => return Err(format!("seção {} ainda não entra na verificação", crate::structural::kind_label(k))),
            })
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use crate::st_portico::Barra;
    use super::*;
    use fenkra_core::*;

    fn s(x: &str) -> String {
        x.to_string()
    }

    /// Viga de tubo quadrado 100x100x5 de 4 m, horizontal, sobre dois nós.
    fn viga() -> (Document, Id) {
        let mut d = Document::new("viga");
        let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0., 0., 0.]), b: PointRef::Fixed([4000., 0., 0.]), start: s("0"), end: s("0") }));
        let id = d.add_feature(FeatureKind::StructMember(StructMember {
            paths: vec![l],
            family: s("Tubo quadrado"),
            designation: s("100x5"),
            kind: SectionKind::TuboQuadrado,
            dims: vec![s("100"), s("5")],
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
            tube_bend: None, fit: Default::default(),
        }));
        (d, id)
    }

    #[test]
    fn caso_vai_e_volta_pelas_propriedades() {
        let (mut d, id) = viga();
        let mut c = CasoPortico::default();
        c.por_apoio([0., 0., 0.], Some([true, true, true, false, false, false]));
        c.por_carga([2000., 0., 0.], [0., 0., -1000., 0., 0., 0.]);
        c.por_q((id, 0), [0., 0., -2.5]);
        c.peso_proprio = true;
        c.gravar(&mut d);
        // arquivo de antes da articulação: sem a propriedade, tudo rígido
        assert!(!d.props.custom.iter().any(|(k, _)| k == ARTICULADAS) && CasoPortico::ler(&d).articuladas.is_empty());
        c.por_articulacao((id, 0), true, true);
        c.gravar(&mut d);
        assert_eq!(portico_do_documento(&d).unwrap().0.barras[0].articulada, [false, true]);
        assert_eq!(CasoPortico::ler(&d), c);
        // tirar tudo limpa as propriedades
        CasoPortico::default().gravar(&mut d);
        assert!(d.props.custom.is_empty());
    }

    #[test]
    fn emenda_so_na_alma_articula_as_duas_pontas() {
        let (mut d, id) = viga();
        let b = Barra { i: 0, j: 1, secao: crate::st_portico::Secao { e: 1., g: 1., area: 1., iy: 1., iz: 1., j: 1. }, ref_y: None, q: [0.; 3], articulada: [false; 2] };
        let origem = [(id, 0), (id, 1)];
        let mut l = Ligacao { tipo: TipoLigacao::Emenda, a: PontaRef { membro: id, trecho: 0, fim: true }, b: Some(PontaRef { membro: id, trecho: 1, fim: false }), sem_mesas: true, ..Default::default() };
        let com = d.add_feature(FeatureKind::StructLigacao(l.clone()));
        let mut p = Portico { nos: vec![], barras: vec![b.clone(), b.clone()] };
        articular(&d, &mut p, &origem);
        assert_eq!([p.barras[0].articulada, p.barras[1].articulada], [[false, true], [true, false]]);
        // com as chapas de mesa o momento passa: continua rígida
        l.sem_mesas = false;
        d.feature_mut(com).unwrap().kind = FeatureKind::StructLigacao(l);
        let mut p = Portico { nos: vec![], barras: vec![b.clone(), b] };
        articular(&d, &mut p, &origem);
        assert_eq!([p.barras[0].articulada, p.barras[1].articulada], [[false; 2]; 2]);
    }

    #[test]
    fn viga_biapoiada_do_documento_bate_com_a_conta_a_mao() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut d, id) = viga();
        let r = crate::recompute(&d);
        assert!(r.status.values().all(|s| *s == crate::Status::Ok));
        // o sólido da viga: 4 m de 100x100x5
        assert_eq!(r.bodies.len(), 1);
        if fenkra_kernel::AVAILABLE {
            let g = crate::structural_groups(&d);
            let corpo = &g[0].shape;
            let area = 100. * 100. - 90. * 90.;
            assert!((corpo.mass().volume - area * 4000.).abs() / (area * 4000.) < 1e-6);
            // referencial local: Z ao longo da barra
            let (lo, hi) = corpo.bbox().unwrap();
            assert!((hi[2] - lo[2] - 4000.).abs() < 0.01 && (hi[1] - lo[1] - 100.).abs() < 0.01 && (hi[0] - lo[0] - 100.).abs() < 0.01, "{lo:?} {hi:?}");
        }
        // sem apoio: recusado com motivo
        assert!(analisar_documento(&d).unwrap_err().contains("sem apoio"));
        let mut c = CasoPortico::default();
        c.por_apoio([0., 0., 0.], Some([true, true, true, true, false, false]));
        c.por_apoio([4000., 0., 0.], Some([false, true, true, false, false, false]));
        c.por_q((id, 0), [0., 0., -2.]);
        c.gravar(&mut d);
        let (p, origem, res) = analisar_documento(&d).unwrap();
        assert_eq!(origem, vec![(id, 0)]);
        assert_eq!(p.nos.len(), 2);
        // q = 2 N/mm, L = 4000 mm: M = qL²/8 = 4 000 000 N·mm; V = qL/2 = 4000 N
        let b = &res.barras[0];
        let m = b.maximo(|e| e.my).max(b.maximo(|e| e.mz));
        assert!((m - 4.0e6).abs() / 4.0e6 < 1e-6, "{m}");
        assert!((b.maximo(|e| e.vy).max(b.maximo(|e| e.vz)) - 4000.).abs() < 1e-6);
        // flecha 5qL⁴/(384EI), I = (100⁴ − 90⁴)/12 = 2 865 833 mm⁴ → 11,63 mm
        let i = (100f64.powi(4) - 90f64.powi(4)) / 12.;
        let f = 5. * 2. * 4000f64.powi(4) / (384. * 200_000. * i);
        let flecha = b.maximo(|e| e.v).max(b.maximo(|e| e.w));
        assert!((flecha - f).abs() / f < 1e-3, "{flecha} {f}");
        // reações: metade da carga em cada apoio, para cima
        let rz: f64 = res.reacoes.iter().map(|r| r[2]).sum();
        assert!((rz - 8000.).abs() < 1e-6, "{rz}");
    }

    #[test]
    fn peso_proprio_usa_a_densidade_do_material() {
        let (mut d, _) = viga();
        d.props.material = s("Aço 1020");
        let mut c = CasoPortico { peso_proprio: true, ..Default::default() };
        c.por_apoio([0., 0., 0.], Some([true; 6]));
        c.gravar(&mut d);
        let (p, _, res) = analisar_documento(&d).unwrap();
        // balanço de 4 m com o próprio peso: q = A·ρ·g; reação = q·L
        let rho = fenkra_core::materiais::densidade("Aço 1020");
        let q = 1900. * rho * 1e-6 * G;
        assert!((p.barras[0].q[2] + q).abs() < 1e-12);
        assert!((res.reacoes[0][2] - q * 4000.).abs() < 1e-6, "{:?}", res.reacoes[0]);
        // momento no engaste qL²/2
        let m = res.barras[0].maximo(|e| e.my).max(res.barras[0].maximo(|e| e.mz));
        assert!((m - q * 4000f64.powi(2) / 2.).abs() / m < 1e-6);
    }
}
