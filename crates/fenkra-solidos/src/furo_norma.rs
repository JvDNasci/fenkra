// SPDX-License-Identifier: LGPL-2.1-or-later
//! B90: furo guiado por norma. Nome da feature com os valores, profundidade de rosca separada da
//! profundidade do furo, folga no fundo em passos de rosca e deslocamento da ponta da broca.
//!
//! Como funciona no kernel: o furo é um cilindro (ou cone, se for cônico) mais o fundo em V da broca,
//! subtraído do corpo. A broca para na profundidade pedida e a ponta em V avança além dela por
//! `raio / tan(ponta/2)`; o deslocamento da ponta soma (ou tira) esse tanto no cilindro, para que o
//! corte não invada outra parede. A rosca modelada é outro corte, helicoidal, que termina no
//! comprimento de rosca: o que vier de "profundidade de rosca", ou a profundidade do furo menos a
//! folga no fundo (em passos), para o macho não bater no fundo.

use super::*;

/// Profundidade do cilindro da broca depois do deslocamento da ponta.
pub fn profundidade_com_ponta(profundidade: f64, deslocamento: f64) -> f64 {
    profundidade + deslocamento
}

/// Deslocamento que faz a ponta em V terminar exatamente na profundidade pedida (a ponta conta na
/// profundidade): negativo, igual ao comprimento do cone.
pub fn deslocamento_ponta_dentro(diametro: f64, angulo_ponta: f64) -> f64 {
    if angulo_ponta <= 1e-6 || angulo_ponta >= 179.9 {
        return 0.;
    }
    -(diametro / 2.) / (angulo_ponta.to_radians() / 2.).tan()
}

/// Comprimento da rosca: profundidade de rosca pedida, ou a do furo menos `folga` passos.
/// Nunca passa da profundidade do furo.
pub fn comprimento_de_rosca(profundidade_furo: f64, profundidade_rosca: Option<f64>, folga_passos: f64, passo: f64) -> f64 {
    let c = match profundidade_rosca {
        Some(p) => p,
        None => profundidade_furo - folga_passos * passo,
    };
    c.min(profundidade_furo)
}

fn num(v: f64) -> String {
    let r = (v * 100.).round() / 100.;
    if (r - r.round()).abs() < 1e-9 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r}").replace('.', ",")
    }
}

/// Tamanho que dá nome ao furo: designação da rosca sem o passo ("M8x1.25" vira "M8"), a norma
/// ("M8 normal" vira "M8") ou o diâmetro.
fn tamanho(h: &Hole, diametro: Option<f64>) -> String {
    if let Some(t) = &h.thread {
        return t.split(['x', 'X']).next().unwrap_or(t).trim().to_string();
    }
    if let Some(s) = h.standard.as_deref() {
        if let Some(p) = s.split_whitespace().next() {
            if p.starts_with(|c: char| c.is_ascii_uppercase()) && p.chars().skip(1).all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
                return p.to_string();
            }
        }
    }
    diametro.map_or_else(|| "Ø?".to_string(), |d| format!("Ø{}", num(d)))
}

/// Nome da feature de furo com os valores: "Furo M8 roscado x 20", "Furo Ø6,6 escareado 90° x passante".
/// Expressões que não avaliam ficam como estão escritas.
pub fn nome_do_furo(h: &Hole, vars: &Vars) -> String {
    let v = |e: &str, n: &str| ev(e, vars, n).ok();
    let diam = v(&h.diameter, "diâmetro");
    let tam = tamanho(h, diam);
    let forma = match &h.kind {
        HoleKind::Simples => String::new(),
        HoleKind::Rebaixado { .. } => " rebaixado".to_string(),
        HoleKind::Escareado { angle, .. } => match v(angle, "ângulo") {
            Some(a) => format!(" escareado {}°", num(a)),
            None => " escareado".to_string(),
        },
        HoleKind::Contrafurado { .. } => " contrafurado".to_string(),
    };
    let rosca = if h.thread.is_some() { " roscado" } else { "" };
    let conico = if v(&h.taper, "conicidade").is_some_and(|t| t.abs() > 1e-9) { " cônico" } else { "" };
    let prof = match &h.depth {
        Extent::Blind(d) | Extent::Symmetric(d) | Extent::TwoSides(d, _) => v(d, "profundidade").map_or_else(|| d.clone(), num),
        Extent::ThroughAll => "passante".to_string(),
        Extent::UpToNext => "até o próximo".to_string(),
        Extent::UpToLast => "até o último".to_string(),
        Extent::UpTo(_) => "até plano".to_string(),
        Extent::UpToSurface(_) => "até superfície".to_string(),
    };
    format!("Furo {tam}{rosca}{conico}{forma} x {prof}")
}

/// Marca de nome automático: "Furo" puro ou o que `nome_do_furo` produz ("Furo ... x ...").
pub fn nome_e_automatico(nome: &str) -> bool {
    let n = nome.trim();
    n == "Furo" || (n.starts_with("Furo ") && n.contains(" x "))
}

/// Atualiza o nome de cada furo cujo nome é automático para os valores atuais. Nomes escolhidos à
/// mão ficam como estão. Devolve quantos nomes mudaram.
pub fn renomear_furos(doc: &mut Document) -> usize {
    let Ok(vars) = doc.eval_params() else { return 0 };
    let mut mudou = 0;
    for f in doc.features.iter_mut() {
        let FeatureKind::Hole(h) = &f.kind else { continue };
        if !nome_e_automatico(&f.name) {
            continue;
        }
        let novo = nome_do_furo(h, &vars);
        if novo != f.name {
            f.name = novo;
            mudou += 1;
        }
    }
    mudou
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rosca_separada_e_folga_em_passos() {
        // furo de 20 com folga de 2 passos de 1,25: rosca de 17,5
        assert!((comprimento_de_rosca(20., None, 2., 1.25) - 17.5).abs() < 1e-12);
        // profundidade de rosca explícita vale mais que a folga
        assert_eq!(comprimento_de_rosca(20., Some(12.), 2., 1.25), 12.);
        // nunca passa do furo
        assert_eq!(comprimento_de_rosca(20., Some(30.), 0., 1.25), 20.);
    }

    #[test]
    fn ponta_dentro_da_profundidade_e_o_cone_inteiro() {
        // Ø8 e 118°: cone de 4 / tan(59°) = 2,40 mm
        let d = deslocamento_ponta_dentro(8., 118.);
        assert!((d + 4. / 59f64.to_radians().tan()).abs() < 1e-12);
        assert_eq!(deslocamento_ponta_dentro(8., 0.), 0.);
    }

    #[test]
    fn nome_automatico_so_vale_para_nomes_automaticos() {
        assert!(nome_e_automatico("Furo"));
        assert!(nome_e_automatico("Furo M8 roscado x 20"));
        assert!(!nome_e_automatico("Furo do eixo"));
    }
}

// ---------------------------------------------------------------- B495: escolha por norma

/// Escolha da primeira etapa do furo normatizado, gravada em `Hole::standard` como
/// "norma|tamanho|ajuste" (e "|sextavada" quando o rebaixo é para cabeça sextavada).
#[derive(Clone, Debug, PartialEq)]
pub struct Escolha {
    pub norma: String,
    /// designação da rosca na norma, ex.: "M6x1"
    pub tamanho: String,
    /// "fino", "normal" ou "folgado" (só no furo de passagem)
    pub folga: String,
    pub sextavada: bool,
}

/// Lê a escolha gravada; também entende o formato antigo ("M6 passagem normal").
pub fn ler_escolha(standard: Option<&str>) -> Escolha {
    let st = standard.unwrap_or_default();
    let p: Vec<&str> = st.split('|').collect();
    if p.len() >= 3 {
        return Escolha { norma: p[0].into(), tamanho: p[1].into(), folga: p[2].into(), sextavada: p.get(3) == Some(&"sextavada") };
    }
    let m = st.split_whitespace().next().unwrap_or("M6");
    let tamanho = hardware::THREADS.iter().find(|t| t.name.starts_with(&format!("{m}x"))).map(|t| t.name).unwrap_or("M6x1");
    let folga = if st.contains("fino") { "fino" } else if st.contains("folgado") { "folgado" } else { "normal" };
    Escolha { norma: "ISO métrica grossa".into(), tamanho: tamanho.into(), folga: folga.into(), sextavada: false }
}

/// Aviso que acompanha o diâmetro do rebaixo sextavado: não há fonte aberta para ele.
pub const SUGESTAO_SOQUETE: &str = "sugestão: confira o diâmetro da sua chave soquete";

/// Nome da rosca na tabela do kernel a partir de "M6" ou "M6x1".
pub fn rosca_de(t: &str) -> Option<&'static str> {
    let t = t.trim().to_ascii_uppercase().replace('X', "x");
    hardware::THREADS.iter().find(|r| r.name.eq_ignore_ascii_case(&t)).or_else(|| hardware::THREADS.iter().find(|r| r.name.starts_with(&format!("{t}x")))).map(|r| r.name)
}

/// Rebaixo (diâmetro, profundidade) para parafuso de cabeça sextavada apertado com chave soquete.
///
/// A altura da cabeça vem da família ISO 4017 da biblioteca (duas fontes). A profundidade soma 0,4 mm
/// (até M6) ou 0,6 mm de folga. O diâmetro é só uma **sugestão** para a chave soquete, sem norma:
/// fica editável e sempre acompanhado de [`SUGESTAO_SOQUETE`].
pub fn rebaixo_sextavado(nominal: f64) -> Option<(f64, f64)> {
    const SUGESTAO: [(f64, f64); 9] = [(3., 11.), (4., 13.), (5., 15.), (6., 18.), (8., 24.), (10., 28.), (12., 33.), (16., 40.), (20., 46.)];
    let d = SUGESTAO.iter().find(|x| (x.0 - nominal).abs() < 1e-6)?.1;
    let k = crate::biblioteca::tamanho("iso4017", &format!("M{nominal}"))?.valor("k")?;
    Some((d, k + if nominal <= 6. { 0.4 } else { 0.6 }))
}

/// Preenche as medidas do furo a partir da escolha. `cabeca`: 0 simples, 1 rebaixado, 2 escareado,
/// 4 contrafurado. Devolve `false` (sem mudar nada) se o tamanho não consta na tabela.
pub fn aplicar_norma(h: &mut Hole, e: &Escolha, cabeca: u8, roscado: bool) -> bool {
    let Some(t) = hardware::thread(&e.tamanho).copied() else { return false };
    let metric = hardware::METRIC.iter().find(|m| (t.major - m.name[1..].parse::<f64>().unwrap_or(0.)).abs() < 1e-6);
    let fi = match e.folga.as_str() {
        "fino" => 0,
        "folgado" => 2,
        _ => 1,
    };
    let passagem = metric.map(|m| m.clearance[fi]).unwrap_or(t.major * [1.05, 1.1, 1.2][fi]);
    h.diameter = format!("{}", if roscado { t.tap_drill } else { (passagem * 100.).round() / 100. });
    h.thread = roscado.then(|| t.name.to_string());
    let (d, p) = if e.sextavada {
        rebaixo_sextavado(t.major).unwrap_or((t.major * 3., t.major * 0.7 + 0.5))
    } else {
        metric.map(|m| (m.cbore_diameter, m.cbore_depth)).unwrap_or((t.major * 1.8, t.major))
    };
    let num = |v: f64| format!("{}", (v * 100.).round() / 100.);
    h.kind = match cabeca {
        1 => HoleKind::Rebaixado { diameter: num(d), depth: num(p) },
        2 => HoleKind::Escareado { diameter: num(metric.map(|m| m.csink_diameter).unwrap_or(t.major * 2.)), angle: "90".into() },
        4 => HoleKind::Contrafurado { diameter: num(d), depth: num(p), angle: "90".into() },
        _ => HoleKind::Simples,
    };
    let cabeca_sext = if e.sextavada { "|sextavada" } else { "" };
    h.standard = Some(format!("{}|{}|{}{cabeca_sext}", e.norma, e.tamanho, e.folga));
    true
}
