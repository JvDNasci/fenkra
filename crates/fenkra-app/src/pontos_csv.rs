// SPDX-License-Identifier: LGPL-2.1-or-later
//! Spline e Polilinha por pontos de um arquivo de texto ou CSV (x, y, z). Os pontos entram no documento como
//! pontos fixos: a peça não depende do arquivo, e carregar de novo troca os pontos.

use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::*;

/// Limite da lista: cada ponto é um campo do painel.
const MAXIMO: usize = 500;

/// (nome, quantos mm valem 1)
const UNIDADES: [(&str, f64); 4] = [("mm", 1.), ("cm", 10.), ("m", 1000.), ("in", 25.4)];

/// Colunas de uma linha. Com ponto e vírgula ou tabulação entre as colunas a vírgula é decimal; só com vírgulas,
/// ela separa as colunas, a não ser que os espaços já façam isso ("1,5 2,5 0").
fn colunas(linha: &str) -> Option<Vec<f64>> {
    let numeros = |partes: Vec<&str>, decimal: bool| -> Option<Vec<f64>> {
        let v: Option<Vec<f64>> = partes
            .into_iter()
            .map(|t| {
                let t = t.trim().trim_matches('"');
                let t = if decimal { t.replace(',', ".") } else { t.to_string() };
                t.parse::<f64>().ok().filter(|x| x.is_finite())
            })
            .collect();
        v.filter(|v| (2..=3).contains(&v.len()))
    };
    if linha.contains([';', '\t']) {
        let mut partes: Vec<&str> = linha.split([';', '\t']).collect();
        while partes.last().is_some_and(|t| t.trim().is_empty()) {
            partes.pop();
        }
        return numeros(partes, true);
    }
    numeros(linha.split(',').collect(), false).or_else(|| numeros(linha.split_whitespace().collect(), true))
}

/// Pontos do texto em mm e se a curva fecha (o último ponto repete o primeiro e sai da lista). Linha vazia,
/// comentário com `#` e um cabeçalho são pulados; outra linha sem números é erro, com o número dela.
pub fn ler(texto: &str, escala: f64) -> Result<(Vec<[f64; 3]>, bool), String> {
    let mut pts: Vec<[f64; 3]> = vec![];
    let mut cabecalho = false;
    for (i, linha) in texto.trim_start_matches('\u{feff}').lines().enumerate() {
        let linha = linha.trim();
        if linha.is_empty() || linha.starts_with('#') {
            continue;
        }
        match colunas(linha) {
            Some(v) => {
                let p = [v[0], v[1], v.get(2).copied().unwrap_or(0.)].map(|x| x * escala);
                // ponto repetido em seguida não define curva
                if pts.last().is_none_or(|q| fenkra_solidos::geo3d::dist(*q, p) > 1e-6) {
                    pts.push(p);
                }
            }
            None if pts.is_empty() && !cabecalho && !linha.starts_with(|c: char| c.is_ascii_digit() || c == '-') => cabecalho = true,
            None => return Err(format!("{} {}: {}", tr("linha"), i + 1, tr("a linha não tem números em x, y e z"))),
        }
    }
    let fecha = pts.len() > 3 && fenkra_solidos::geo3d::dist(pts[0], pts[pts.len() - 1]) < 1e-6;
    if fecha {
        pts.pop();
    }
    if pts.len() < 2 {
        return Err(tr("o arquivo precisa de pelo menos 2 pontos diferentes").into());
    }
    if pts.len() > MAXIMO {
        return Err(tr("o arquivo tem pontos demais (use até 500)").into());
    }
    Ok((pts, fecha))
}

/// Troca os pontos da curva; as tangentes fixadas eram dos pontos antigos e saem.
pub fn aplicar(k: &mut RefKind, pts: &[[f64; 3]], fecha: bool) {
    let novos: Vec<PointRef> = pts.iter().map(|p| PointRef::Fixed(*p)).collect();
    match k {
        RefKind::Spline { points, closed, tangents } => {
            (*points, *closed) = (novos, fecha);
            tangents.clear();
        }
        RefKind::Polyline { points, closed } => (*points, *closed) = (novos, fecha),
        _ => {}
    }
}

pub fn painel(ui: &mut egui::Ui, id: Id, k: &mut RefKind) {
    let chave = egui::Id::new(("pontos_csv", id.0));
    let (mut un, mut nota): (usize, Option<Result<usize, String>>) = ui.data(|d| d.get_temp(chave)).unwrap_or_default();
    ui.horizontal(|ui| {
        if ui.button(tr("Pontos de arquivo…")).on_hover_text(tr("Troca os pontos da curva pelos de um arquivo de texto ou CSV com colunas x, y e z. Aceita vírgula ou ponto decimal.")).clicked() {
            if let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Tabela de pontos"), &["csv", "txt"]).pick_file() {
                let lido = std::fs::read(&p).map_err(|e| format!("{}: {e}", tr("não consegui ler o arquivo"))).and_then(|b| ler(&String::from_utf8_lossy(&b), UNIDADES[un].1));
                nota = Some(lido.map(|(pts, fecha)| {
                    aplicar(k, &pts, fecha);
                    pts.len()
                }));
            }
        }
        egui::ComboBox::from_id_salt(("un_csv", id.0)).width(48.).selected_text(UNIDADES[un].0).show_ui(ui, |ui| {
            for (i, (nome, _)) in UNIDADES.iter().enumerate() {
                ui.selectable_value(&mut un, i, *nome);
            }
        }).response.on_hover_text(tr("Unidade do arquivo"));
    });
    match &nota {
        Some(Ok(n)) => {
            ui.label(RichText::new(format!("{n} {}", tr("pontos carregados"))).weak().small());
        }
        Some(Err(e)) => {
            ui.label(RichText::new(crate::i18n::tr_msg(&e).to_string()).small().color(crate::theme::st_err()));
        }
        None => {}
    }
    ui.data_mut(|d| d.insert_temp(chave, (un, nota)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_os_formatos_comuns() {
        let certo = vec![[1.5, 2., 0.], [3., -4.25, 5.]];
        for t in ["1.5,2,0\n3,-4.25,5", "x;y;z\n1,5;2;0\n3;-4,25;5\n", "# nota\n1,5 2 0\n\n3 -4,25 5", "\u{feff}1.5\t2\t0\r\n3\t-4.25\t5\t\r\n"] {
            assert_eq!(ler(t, 1.).unwrap(), (certo.clone(), false), "{t:?}");
        }
        // duas colunas: z = 0; polegada vale 25,4 mm
        assert_eq!(ler("0;0\n1;2", 25.4).unwrap().0, vec![[0.; 3], [25.4, 50.8, 0.]]);
    }

    #[test]
    fn fecha_pela_repeticao_do_primeiro_e_recusa_o_que_nao_e_ponto() {
        let (p, fecha) = ler("0,0,0\n10,0,0\n10,10,0\n0,0,0", 1.).unwrap();
        assert!(fecha && p.len() == 3);
        assert!(ler("0;0;0\n1;a;2", 1.).unwrap_err().contains('2'), "diz a linha");
        assert!(ler("0;0;0\n0;0;0", 1.).is_err(), "um ponto só");
        let muitos: String = (0..501).map(|i| format!("{i};0;0\n")).collect();
        assert!(ler(&muitos, 1.).is_err());
    }

    #[test]
    fn a_spline_do_arquivo_passa_pelos_pontos() {
        let mut k = RefKind::Spline { points: vec![crate::slots::point(); 3], closed: false, tangents: vec![None, Some(SplineTan { dir: [1., 0., 0.], tension: 1. })] };
        let (pts, fecha) = ler("0;0;0\n10;5;0\n20;0;8", 1.).unwrap();
        aplicar(&mut k, &pts, fecha);
        let mut d = Document::new("spline por arquivo");
        let id = d.add_geometry(k);
        let r = fenkra_solidos::recompute(&d);
        let c = &r.curves.iter().find(|c| c.id == id).expect("curva").pts;
        for p in &pts {
            assert!(c.iter().any(|q| fenkra_solidos::geo3d::dist(*p, *q) < 1e-6), "{p:?}");
        }
    }
}
