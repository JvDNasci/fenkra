// SPDX-License-Identifier: LGPL-2.1-or-later
//! Soltar arquivo na janela: documento do Fenkra abre (em aba nova), DXF/DWG sobre uma folha entra
//! como carimbo ou como desenho, o resto vai para o painel de importar, que pede confirmação.

use super::*;
use super::salvar::Acao;

/// O que fazer com o arquivo solto.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Destino {
    Abrir,
    NaFolha,
    Importar,
}

pub(crate) fn destino(p: &std::path::Path, na_folha: bool) -> Destino {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "fkp" | "fka" | "fkd" => Destino::Abrir,
        "dxf" | "dwg" if na_folha => Destino::NaFolha,
        _ => Destino::Importar,
    }
}

impl App {
    /// Chamada uma vez por quadro.
    pub(super) fn soltar_arquivos(&mut self, ctx: &egui::Context) {
        let (sobre, soltos) = ctx.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>()));
        if sobre {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("soltar_arquivo")));
            let r = ctx.content_rect();
            let v = ctx.global_style().visuals.clone();
            let g = p.layout_no_wrap(tr("Solte para abrir ou importar").to_string(), egui::FontId::proportional(20.), v.strong_text_color());
            let caixa = egui::Rect::from_center_size(r.center(), g.size() + egui::vec2(32., 20.));
            p.rect_filled(caixa, 6., v.window_fill);
            p.rect_stroke(caixa, 6., egui::Stroke::new(2., crate::theme::accent(&v)), egui::StrokeKind::Outside);
            p.galley(caixa.center() - g.size() / 2., g, v.strong_text_color());
        }
        for caminho in soltos {
            match destino(&caminho, self.dwg.is_some() && self.settings.bench == crate::settings::Bench::Desenho) {
                // abre em aba nova: o que não foi salvo continua na aba dele
                Destino::Abrir => self.com_confirmacao(Acao::AbrirCaminho(caminho)),
                Destino::NaFolha => self.solto_na_folha = Some(caminho),
                Destino::Importar => self.abrir_painel_importar(caminho),
            }
        }
        self.perguntar_o_que_e_o_desenho(ctx);
    }

    /// DXF/DWG solto sobre a folha: carimbo ou desenho.
    fn perguntar_o_que_e_o_desenho(&mut self, ctx: &egui::Context) {
        let Some(caminho) = self.solto_na_folha.clone() else { return };
        let mut escolha = None;
        let nome = caminho.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        egui::Window::new(tr("Importar na folha")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| {
            ui.label(nome);
            ui.horizontal(|ui| {
                if ui.button(tr("Como desenho")).clicked() {
                    escolha = Some(Some(false));
                }
                if ui.button(tr("Como carimbo")).clicked() {
                    escolha = Some(Some(true));
                }
                if ui.button(tr("Cancelar")).clicked() {
                    escolha = Some(None);
                }
            });
        });
        let Some(escolha) = escolha else { return };
        self.solto_na_folha = None;
        if let (Some(carimbo), Some(st)) = (escolha, self.dwg.as_mut()) {
            if let Some(erro) = crate::dwg_ui::soltar_2d(st, &caminho, carimbo) {
                self.toast(erro, true);
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cada_tipo_vai_para_o_seu_lugar() {
        let d = |n: &str, f: bool| destino(std::path::Path::new(n), f);
        assert_eq!(d("eixo.FKP", false), Destino::Abrir);
        assert_eq!(d("m.fka", true), Destino::Abrir);
        assert_eq!(d("c.dxf", true), Destino::NaFolha);
        assert_eq!(d("c.dxf", false), Destino::Importar);
        assert_eq!(d("p.step", true), Destino::Importar);
        assert_eq!(d("sem_extensao", false), Destino::Importar);
    }
}
