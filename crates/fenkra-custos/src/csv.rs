// SPDX-License-Identifier: LGPL-2.1-or-later
//! CSV com ponto e vírgula e vírgula decimal, como a planilha em português abre.

use crate::conta::{CustoItem, Origem, Quem};
use crate::modelo::ModeloCusto;

/// Campo de texto pronto para o CSV: com aspas quando precisa. Texto que a planilha leria como fórmula
/// (começa com `=`, `+`, `-`, `@`) ganha um apóstrofo: nome de peça não executa nada.
pub fn campo(t: &str) -> String {
    let t = if t.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{t}") } else { t.to_string() };
    if t.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t
    }
}

fn num(v: f64) -> String {
    let t = format!("{v:.6}");
    t.trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

/// A conta de um item, linha a linha, com o total embaixo. `tr` traduz os rótulos.
pub fn csv_do_item(c: &CustoItem, m: &ModeloCusto, tr: &dyn Fn(&'static str) -> String) -> String {
    let mut t = format!("{};{};{};{};{};{}\n", tr("parcela"), tr("quantidade"), tr("unidade"), tr("taxa"), tr("valor"), tr("origem do preço"));
    for l in &c.linhas {
        let nome = match &l.origem {
            Origem::Material { material, perfil, .. } if perfil.is_empty() => material.clone(),
            Origem::Material { material, perfil, .. } => format!("{perfil} ({material})"),
            Origem::Processo { nome, quem: Quem::Maquina, .. } => format!("{nome} ({})", tr("máquina")),
            Origem::Processo { nome, quem: Quem::Pessoa, .. } => format!("{nome} ({})", tr("pessoa")),
            Origem::Compra(x) => x.item.clone(),
        };
        t += &format!("{};{};{};{};{};{}\n", campo(&nome), num(l.quantidade), l.unidade, l.taxa.texto(','), l.valor.texto(','), tr(if l.exemplo { "exemplo" } else { "confirmado" }));
    }
    let v = |x: Option<crate::Valor>| x.map_or_else(|| tr("pendente"), |x| x.texto(','));
    t += &format!("{};;;;{};\n", tr("custo"), v(c.custo()));
    t += &format!("{};{};%;;{};\n", tr("margem"), num(m.margem_pct), v(c.margem()));
    t += &format!("{};;;;{};\n", tr("preço"), v(c.preco()));
    t += &format!("{};{};;;;\n", tr("modelo de custo"), campo(&format!("{} rev. {} ({})", m.nome, m.revisao, m.moeda.simbolo)));
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{custear, Quantidades, Uso};

    #[test]
    fn campo_protege_separador_aspas_e_formula() {
        assert_eq!(campo("Chapa"), "Chapa");
        assert_eq!(campo("a;\"b\""), "\"a;\"\"b\"\"\"");
        assert_eq!(campo("=1+1"), "'=1+1");
    }

    #[test]
    fn pendente_sai_escrito_e_a_soma_bate() {
        let m = ModeloCusto::de_exemplo();
        let tr = |s: &'static str| s.to_string();
        let q = Quantidades { usos: vec![Uso { material: "Aço 1020".into(), massa_kg: Some(1.), ..Default::default() }], dobras: 1, ..Default::default() };
        let t = csv_do_item(&custear(&q, 1, &m), &m, &tr);
        // 1,1 kg × 10,00 = 11,00; 11 min = 0,183333 h × 100,00 = 18,33 e × 50,00 = 9,17; soma 38,50
        assert!(t.contains("Aço 1020;1,1;kg;10,00;11,00;exemplo"), "{t}");
        assert!(t.contains("Dobra (máquina);0,183333;h;100,00;18,33;exemplo") && t.contains("custo;;;;38,50;"), "{t}");
        let t = csv_do_item(&custear(&Quantidades { solda_m: 1., ..Default::default() }, 1, &m), &m, &tr);
        assert!(t.contains("custo;;;;pendente;") && t.contains("preço;;;;pendente;"), "{t}");
    }
}
