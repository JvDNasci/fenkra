// SPDX-License-Identifier: LGPL-2.1-or-later
//! B598: os menus Arquivo e Editar do topo, com ícone, atalho alinhado à direita e separadores; e a
//! captura, sem mouse, dos menus e das opções de aparência do 3D.

use super::*;
use crate::acabamento_ui::item;

impl App {
    pub(super) fn menu_arquivo(&mut self, ui: &mut egui::Ui) {
        crate::acabamento_ui::menu(ui);
        if item(ui, None, tr("Tela inicial"), "", true).clicked() {
            self.started = false;
            self.inicio_pelo_menu = true;
            ui.ctx().request_repaint();
            ui.close();
        }
        ui.separator();
        if item(ui, Some("nova_peca"), tr("Nova peça"), "", true).clicked() {
            self.com_confirmacao(Acao::NovaPeca);
            ui.close();
        }
        if item(ui, Some("exemplo"), tr("Nova peça de exemplo"), "", true).clicked() {
            self.com_confirmacao(Acao::Exemplo);
            ui.close();
        }
        if item(ui, Some("des_abrir"), tr("Abrir peça…"), "Ctrl+O", true).clicked() {
            self.com_confirmacao(Acao::AbrirDialogo);
            ui.close();
        }
        if item(ui, Some("salvar"), tr("Salvar"), "Ctrl+S", true).clicked() {
            self.salvar_ativo();
            ui.close();
        }
        if item(ui, None, tr("Salvar como…"), "", true).on_hover_text(tr("Grava uma cópia e decide o que fazer com as peças que ela usa.")).clicked() {
            self.abrir_salvar_como(ui.ctx());
            ui.close();
        }
        ui.separator();
        let importar = item(ui, Some("importar_arquivo"), tr("Importar STEP, IGES, BREP, DXF ou árvore…"), "", true);
        let (nome, frase, passos) = crate::toolbar::TEXTO_IMPORTAR;
        if crate::icons::hover_help(ui, importar, tr(nome), tr(frase), tr(passos)).clicked() {
            self.com_confirmacao(Acao::Importar);
            ui.close();
        }
        if item(ui, Some("saida"), tr("Salvar e exportar…"), "", true).on_hover_text(tr("Todos os formatos de gravação e exportação, agrupados: salvar, troca com outros CADs, malha, fabricação com nesting e dados.")).clicked() {
            self.abrir_gerenciador();
            ui.close();
        }
        ui.separator();
        if item(ui, Some("novo_projeto"), tr("Novo projeto…"), "", true).clicked() {
            self.new_project();
            ui.close();
        }
        if item(ui, Some("abrir_projeto"), tr("Abrir projeto…"), "", true).clicked() {
            self.open_project();
            ui.close();
        }
    }

    pub(super) fn menu_editar(&mut self, ui: &mut egui::Ui) {
        crate::acabamento_ui::menu(ui);
        let rot_desf = match self.hist.nome_desfazer() {
            Some(n) => format!("{} {n}", tr("Desfazer")),
            None => tr("Desfazer").to_string(),
        };
        if item(ui, None, rot_desf, "Ctrl+Z", self.hist.pode_desfazer()).clicked() {
            self.undo();
            ui.close();
        }
        let rot_ref = match self.hist.nome_refazer() {
            Some(n) => format!("{} {n}", tr("Refazer")),
            None => tr("Refazer").to_string(),
        };
        if item(ui, None, rot_ref, "Ctrl+Y", self.hist.pode_refazer()).clicked() {
            self.redo();
            ui.close();
        }
        ui.separator();
        let coluna = egui::Image::new(crate::icons::get("salvar")).fit_to_exact_size(egui::vec2(16., 16.)).tint(Color32::TRANSPARENT);
        ui.menu_image_text_button(coluna, tr("Histórico da peça"), |ui| {
            crate::acabamento_ui::menu(ui);
            self.menu_historico(ui)
        });
        if item(ui, None, tr("Diagnóstico…"), "", true).clicked() {
            self.abrir_diagnostico();
            ui.close();
        }
    }

    /// Desenvolvimento: `FENKRA_DEMO_JANELA=aparencia3d` ou `menus`, redesenhada a cada quadro.
    pub(super) fn demo_acabamento(&mut self, ctx: &egui::Context, nome: &str) {
        if ctx.input(|i| i.time) < 2. {
            return;
        }
        self.started = true;
        if nome == "aparencia3d" {
            egui::Window::new(tr("Aparência do 3D")).fixed_pos([320., 100.]).fixed_size([360., 560.]).show(ctx, |ui| crate::acabamento_ui::pagina_aparencia_3d(ui, &mut self.settings));
            return;
        }
        for (k, x) in [320., 700.].into_iter().enumerate() {
            egui::Area::new(egui::Id::unique(("demo_menu", k))).order(egui::Order::Foreground).fixed_pos([x, 100.]).show(ctx, |ui| {
                egui::containers::menu::menu_style(ui.style_mut());
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| if k == 0 { self.menu_arquivo(ui) } else { self.menu_editar(ui) });
                });
            });
        }
    }
}
