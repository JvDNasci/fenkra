// SPDX-License-Identifier: LGPL-2.1-or-later
//! A parte "Realidade aumentada" do painel Exportar visualização (B184, ADR 0144). Experimental.
//!
//! Grava uma pasta com a página e os dois modelos, um para cada sistema de celular e tablet. O código QR aparece no painel e na
//! página; ele só serve depois que a pasta estiver publicada no endereço informado.

use crate::i18n::tr;
use eframe::egui::{self, Color32, Rect, RichText};
use fenkra_pacote::qr::{self, Qr};
use fenkra_pacote::ra::{self, Aviso, Pedido, Saida};
use std::path::{Path, PathBuf};

/// Lado do código QR no painel.
const LADO_QR: f32 = 180.;

#[derive(Default)]
pub(super) struct Escolha {
    pub pedido: Pedido,
    /// o endereço já conferido e o código dele: só refaz quando o texto muda
    conferido: Option<(String, Result<Option<Qr>, String>)>,
    /// medida em metros e avisos da última exportação
    pub feito: Option<([f64; 3], Vec<Aviso>)>,
}

impl Escolha {
    fn conferir(&mut self) -> &Result<Option<Qr>, String> {
        let t = &self.pedido.endereco;
        if self.conferido.as_ref().is_none_or(|c| c.0 != *t) {
            let r = ra::endereco(t).and_then(|e| e.map(|e| qr::gerar(&e)).transpose());
            self.conferido = Some((t.clone(), r));
        }
        &self.conferido.as_ref().expect("acabou de ser preenchido").1
    }

    /// Campos da opção. Devolve `true` quando algo mudou, porque o que foi gravado antes deixa de valer.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut mudou = false;
        ui.label(RichText::new(tr("Experimental: ainda não foi conferido em aparelhos de verdade. A medida na câmera é aproximada.")).small());
        egui::Grid::new("visualizacao_ra").num_columns(2).show(ui, |ui| {
            ui.label(tr("Endereço"));
            mudou |= ui.add(egui::TextEdit::singleline(&mut self.pedido.endereco).hint_text("https://exemplo.org/modelo/").desired_width(190.)).on_hover_text(tr("Onde a pasta vai ficar publicada. Precisa começar com https:// e ser público. Exemplo: https://exemplo.org/modelo/. Em branco, sai sem o código QR e o botão não funciona em parte dos aparelhos.")).changed();
            ui.end_row();
            ui.label(tr("Título"));
            mudou |= ui.add(egui::TextEdit::singleline(&mut self.pedido.titulo).desired_width(190.)).on_hover_text(tr("Título da página. Em branco, usa \"Modelo em tamanho real\"; o nome do projeto não vai.")).changed();
            ui.end_row();
        });
        let aviso = ui.visuals().warn_fg_color;
        match self.conferir() {
            Err(e) => {
                ui.label(RichText::new(e.as_str()).color(aviso));
            }
            Ok(None) => {}
            Ok(Some(q)) => {
                desenhar(ui, q);
                ui.label(RichText::new(tr("Publique a pasta neste endereço e aponte a câmera do celular para o código.")).small());
            }
        }
        if let Some((m, avisos)) = &self.feito {
            ui.label(crate::app::loc(format!("{}: {:.3} × {:.3} × {:.3} m", tr("Largura × altura × profundidade"), m[0], m[1], m[2])));
            for a in avisos {
                ui.label(RichText::new(texto_do_aviso(a)).color(aviso));
            }
        }
        egui::CollapsingHeader::new(tr("Como publicar")).id_salt("visualizacao_ra_como").default_open(true).show(ui, |ui| {
            ui.label(RichText::new(tr("Envie os três arquivos da pasta para um site seu com https://. O aplicativo de realidade aumentada do aparelho busca o modelo nesse endereço: o arquivo guardado no aparelho não abre. O servidor precisa entregar .usdz como model/vnd.usdz+zip.")).small());
        });
        mudou
    }
}

/// Preto no branco em qualquer tema: é o contraste que a câmera precisa para ler.
fn desenhar(ui: &mut egui::Ui, q: &Qr) {
    let (area, resposta) = ui.allocate_exact_size(egui::Vec2::splat(LADO_QR), egui::Sense::hover());
    let total = q.lado + 2 * qr::MARGEM;
    let passo = LADO_QR / total as f32;
    let p = ui.painter();
    p.rect_filled(area, 0., Color32::WHITE);
    for y in 0..q.lado {
        let mut x = 0;
        while x < q.lado {
            let inicio = x;
            while q.escuro(x, y) {
                x += 1;
            }
            if x > inicio {
                // uma faixa por corrida de escuros, para não aparecer risco entre os módulos
                let canto = |a: usize, b: usize| area.min + egui::vec2((a + qr::MARGEM) as f32, (b + qr::MARGEM) as f32) * passo;
                p.rect_filled(Rect::from_min_max(canto(inicio, y), canto(x, y + 1)), 0., Color32::BLACK);
            }
            x += 1;
        }
    }
    resposta.on_hover_text(tr("Código QR do endereço da página."));
}

fn texto_do_aviso(a: &Aviso) -> String {
    match a {
        Aviso::Tamanho(mb) => format!("{} ({mb:.1} MB). {}", tr("Modelo pesado para o celular"), tr("Marque Versão simplificada.")),
        Aviso::Triangulos(n) => format!("{} ({n}). {}", tr("Triângulos demais para o celular"), tr("Marque Versão simplificada.")),
        Aviso::Cores(n) => format!("{} ({n}).", tr("Mais de 10 cores: pode abrir devagar em alguns celulares")),
        Aviso::SemEndereco => tr("Sem endereço: a página saiu sem o código QR e o botão não funciona em parte dos aparelhos.").to_string(),
    }
}

/// Pasta nova dentro da escolhida, com nome que serve num endereço. Não mistura com o que já está lá.
pub(super) fn pasta_de_saida(escolhida: &Path) -> PathBuf {
    (1..).map(|n| escolhida.join(if n == 1 { "realidade-aumentada".to_string() } else { format!("realidade-aumentada-{n}") })).find(|p| !p.exists()).expect("sempre há um número livre")
}

/// Grava os arquivos na pasta e devolve o tamanho total em bytes.
pub(super) fn gravar(pasta: &Path, s: &Saida) -> std::io::Result<usize> {
    std::fs::create_dir_all(pasta)?;
    for (nome, dados) in &s.arquivos {
        std::fs::write(pasta.join(nome), dados)?;
    }
    Ok(s.arquivos.iter().map(|a| a.1.len()).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textos(e: &mut Escolha) -> (String, usize) {
        let ctx = egui::Context::default();
        let (mut textos, mut quadros) = (vec![], 0);
        for _ in 0..2 {
            let entrada = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400., 900.))), ..Default::default() };
            let mut saida = ctx.run_ui(entrada, |ui| {
                e.ui(ui);
            });
            saida.textures_delta.clear();
            textos = saida.shapes.iter().filter_map(|s| match &s.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            }).collect();
            quadros = saida.shapes.iter().filter(|s| matches!(&s.shape, egui::epaint::Shape::Rect(r) if r.fill == Color32::BLACK)).count();
        }
        (textos.join("\n"), quadros)
    }

    #[test]
    fn painel_diz_que_e_experimental_e_mostra_o_codigo_so_com_endereco_bom() {
        let mut e = Escolha::default();
        let (t, q) = textos(&mut e);
        assert!(t.contains("Experimental") && t.contains("Como publicar") && t.contains("não abre"), "{t}");
        assert_eq!(q, 0);
        e.pedido.endereco = "http://exemplo.org".into();
        let (t, q) = textos(&mut e);
        assert!(t.contains("https://") && q == 0, "{t}");
        e.pedido.endereco = "https://exemplo.org/ra/".into();
        let (t, q) = textos(&mut e);
        assert!(t.contains("aponte a câmera") && q > 50, "{q} faixas\n{t}");
    }

    #[test]
    fn avisos_e_medida_aparecem_depois_de_gravar() {
        let mut e = Escolha { feito: Some(([0.255, 0.1, 0.1], vec![Aviso::Triangulos(150_000), Aviso::SemEndereco])), ..Default::default() };
        let (t, _) = textos(&mut e);
        assert!(t.contains("0,255 × 0,100 × 0,100 m") && t.contains("150000") && t.contains("Sem endereço"), "{t}");
    }

    #[test]
    fn pasta_nova_nao_cobre_a_que_existe() {
        let base = std::env::temp_dir().join(format!("fenkra_b184_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let a = pasta_de_saida(&base);
        let s = Saida { arquivos: vec![("index.html", vec![1, 2, 3]), ("modelo.glb", vec![4])], avisos: vec![], medida: [1.; 3], qr: None };
        assert_eq!(gravar(&a, &s).unwrap(), 4);
        assert_eq!(std::fs::read(a.join("index.html")).unwrap(), [1, 2, 3]);
        let b = pasta_de_saida(&base);
        assert!(a.ends_with("realidade-aumentada") && b.ends_with("realidade-aumentada-2"));
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn textos_da_realidade_aumentada_tem_traducao() {
        let fonte = include_str!("visualizacao_ra.rs").split("#[cfg(test)]").next().unwrap();
        for t in fonte.split("tr(\"").skip(1).filter_map(|t| t.split("\")").next()) {
            let t = t.replace("\\\"", "\"");
            assert!(crate::i18n::tem_traducao(&t), "sem tradução: {t}");
        }
    }
}
