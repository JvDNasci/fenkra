// SPDX-License-Identifier: LGPL-2.1-or-later
//! B570: biblioteca de materiais de chapa. Cada linha tem o raio mínimo de dobra e a rampa mínima de
//! joggle em múltiplos da espessura e o fator K. Só tem `fonte` o raio conferido numa publicação
//! registrada em `docs/arquitetura/procedencia.md`; sem fonte, os valores são sugestão de partida e a
//! interface diz isso. O fator K e o joggle não têm fonte em nenhuma linha.

use crate::doc::SheetParams;
use std::collections::HashMap;

pub struct MaterialChapa {
    /// nome gravado em `SheetParams::material`: não renomear
    pub nome: &'static str,
    pub familia: &'static str,
    /// raio interno mínimo, em múltiplos da espessura
    pub raio_t: f64,
    pub k: f64,
    /// rampa mínima de joggle, em múltiplos da espessura
    pub joggle_t: f64,
    /// publicação de onde veio o raio mínimo (`None` = sugestão sem fonte)
    pub fonte_raio: Option<&'static str>,
}

const FAA: Option<&str> = Some("FAA AC 43.13-1B, tabela 4-6");

const fn m(nome: &'static str, familia: &'static str, raio_t: f64, k: f64, joggle_t: f64, fonte_raio: Option<&'static str>) -> MaterialChapa {
    MaterialChapa { nome, familia, raio_t, k, joggle_t, fonte_raio }
}

/// Materiais da chapa, agrupados por família.
pub const SHEET_MATERIALS: &[MaterialChapa] = &[
    m("Aço carbono (SAE 1010/1020)", "Aço", 1.0, 0.42, 3.0, None),
    m("Aço galvanizado", "Aço", 1.0, 0.42, 3.0, None),
    m("Aço alta resistência (S355)", "Aço", 1.5, 0.45, 4.0, None),
    m("Aço AISI 4130 (normalizado)", "Aço", 2.0, 0.44, 4.0, None),
    m("Aço inox 304", "Aço inox", 1.5, 0.45, 4.0, None),
    m("Aço inox 316", "Aço inox", 1.5, 0.45, 4.0, None),
    m("Aço inox 430", "Aço inox", 1.0, 0.44, 3.0, None),
    m("Alumínio 1100-H14", "Alumínio", 0.5, 0.40, 2.5, None),
    m("Alumínio 3003-H14", "Alumínio", 1.0, 0.41, 2.5, None),
    // raio: o maior da faixa de espessuras da liga na tabela
    m("Alumínio 5052-H32", "Alumínio", 1.5, 0.43, 3.0, FAA),
    m("Alumínio 6061-O", "Alumínio", 1.0, 0.41, 3.0, None),
    m("Alumínio 6061-T6", "Alumínio", 4.0, 0.45, 4.0, FAA),
    m("Alumínio aeronáutico 2024-O", "Alumínio aeronáutico", 1.5, 0.41, 3.0, None),
    m("Alumínio aeronáutico 2024-T3", "Alumínio aeronáutico", 5.0, 0.45, 4.0, None),
    m("Alumínio aeronáutico 2024-T42", "Alumínio aeronáutico", 5.0, 0.45, 4.0, None),
    m("Alumínio aeronáutico Alclad 2024-T3", "Alumínio aeronáutico", 4.0, 0.45, 4.0, None),
    m("Alumínio aeronáutico 7075-O", "Alumínio aeronáutico", 2.0, 0.42, 3.0, None),
    m("Alumínio aeronáutico 7075-T6", "Alumínio aeronáutico", 6.0, 0.46, 4.0, None),
    m("Alumínio aeronáutico Alclad 7075-T6", "Alumínio aeronáutico", 6.0, 0.46, 4.0, None),
    m("Cobre", "Cobre e latão", 0.5, 0.40, 2.5, None),
    m("Latão", "Cobre e latão", 0.8, 0.42, 3.0, None),
    m("Titânio comercialmente puro (grau 2)", "Titânio", 2.5, 0.44, 4.0, None),
    // raio: a ficha dá 4,5 t abaixo de 1,78 mm e 5 t acima; vale o maior
    m("Titânio Ti-6Al-4V", "Titânio", 5.0, 0.45, 4.0, Some("Smiths Metal Centres, ficha Ti-6Al-4V grau 5")),
];

/// Linha da biblioteca pelo nome.
pub fn material_de_chapa(nome: &str) -> Option<&'static MaterialChapa> {
    SHEET_MATERIALS.iter().find(|x| x.nome == nome)
}

/// Raio, fator K e rampa de joggle (mm) sugeridos para o material e a espessura.
pub fn sheet_suggest(material: &str, t: f64) -> Option<(f64, f64, f64)> {
    material_de_chapa(material).map(|x| ((x.raio_t * t * 100.).round() / 100., x.k, x.joggle_t * t))
}

/// Minúsculas e sem acento, para a busca.
fn simples(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Materiais cujo nome ou família contém todas as palavras da busca (vazia = todos).
pub fn busca_materiais(texto: &str) -> Vec<&'static MaterialChapa> {
    let palavras: Vec<String> = simples(texto).split_whitespace().map(str::to_string).collect();
    SHEET_MATERIALS
        .iter()
        .filter(|x| {
            let alvo = simples(&format!("{} {}", x.nome, x.familia));
            palavras.iter().all(|p| alvo.contains(p.as_str()))
        })
        .collect()
}

/// Ao trocar o material ou a espessura no painel, põe o raio mínimo e o fator K da tabela. Trocar o
/// material sempre aplica; trocar só a espessura aplica quando o raio ainda era o da tabela (um raio
/// digitado pela pessoa fica).
pub fn aplica_tabela(antes: &SheetParams, depois: &mut SheetParams, vars: &HashMap<String, f64>) {
    let trocou_material = antes.material != depois.material;
    if !trocou_material && antes.thickness == depois.thickness {
        return;
    }
    let num = |s: &str| crate::expr::eval_str(s, vars).ok();
    let Some(t) = num(&depois.thickness).filter(|t| *t > 0.) else { return };
    let Some((raio, k, _)) = sheet_suggest(&depois.material, t) else { return };
    let era_da_tabela = num(&antes.thickness)
        .and_then(|t0| sheet_suggest(&antes.material, t0))
        .is_some_and(|(r0, ..)| num(&antes.radius).is_some_and(|r| (r - r0.max(0.01)).abs() < 1e-9));
    if trocou_material || era_da_tabela {
        depois.radius = format!("{}", raio.max(0.01));
        depois.k = format!("{k}");
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn valores_com_fonte_e_nomes_unicos() {
        // 6061-T6, espessura 2: raio 4 t = 8; 5052-H32: 1,5 t = 3; titânio: 5 t = 10
        for (nome, raio) in [("Alumínio 6061-T6", 8.), ("Alumínio 5052-H32", 3.), ("Titânio Ti-6Al-4V", 10.)] {
            assert_eq!(sheet_suggest(nome, 2.).unwrap().0, raio, "{nome}");
            assert!(material_de_chapa(nome).unwrap().fonte_raio.is_some(), "{nome}");
        }
        for (i, a) in SHEET_MATERIALS.iter().enumerate() {
            assert!(SHEET_MATERIALS.iter().skip(i + 1).all(|b| b.nome != a.nome), "{} repetido", a.nome);
            assert!(a.raio_t > 0. && (0.3..=0.5).contains(&a.k) && a.joggle_t > 0., "{}", a.nome);
        }
        assert!(material_de_chapa("Alumínio aeronáutico 7075-T6").unwrap().fonte_raio.is_none());
    }

    #[test]
    fn busca_ignora_acento_e_junta_palavras() {
        assert_eq!(busca_materiais("").len(), SHEET_MATERIALS.len());
        let r = busca_materiais("aluminio 2024");
        assert_eq!(r.len(), 4, "O, T3, T42 e Alclad T3");
        assert!(busca_materiais("inox").iter().all(|x| x.familia == "Aço inox"));
        assert!(busca_materiais("unobtânio").is_empty());
    }

    #[test]
    fn troca_de_material_aplica_e_raio_digitado_fica() {
        let v = HashMap::new();
        let antes = SheetParams::default(); // espessura 2, raio 2, K 0,44
        let mut d = antes.clone();
        d.material = "Alumínio 6061-T6".into();
        aplica_tabela(&antes, &mut d, &v);
        assert_eq!((d.radius.as_str(), d.k.as_str()), ("8", "0.45"));
        // só a espessura: o raio era o da tabela, acompanha (4 × 3 = 12)
        let mut e = d.clone();
        e.thickness = "3".into();
        aplica_tabela(&d, &mut e, &v);
        assert_eq!(e.radius, "12");
        // raio digitado: a espessura não mexe nele
        let mut f = d.clone();
        f.radius = "10".into();
        let mut g = f.clone();
        g.thickness = "1".into();
        aplica_tabela(&f, &mut g, &v);
        assert_eq!(g.radius, "10");
    }
}
