// SPDX-License-Identifier: LGPL-2.1-or-later
//! B193: pontos de leitura sobre o resultado da simulação e o gráfico entre os dois últimos.

use crate::i18n::tr;
use crate::render::Camera;
use crate::simulacao_ui::{balao, fraco, n3, texto_fator};
use eframe::egui::{self, Pos2, Rect, Stroke};
use fenkra_simulacao::leitura::{em, linha, Leitura};
use fenkra_simulacao::Resultado;
use glam::Vec3;

/// Pontos de leitura que cabem num estudo sem virar confusão no 3D.
const MAXIMO: usize = 12;
/// Leituras ao longo da reta entre dois pontos.
const PASSOS: usize = 61;

#[derive(Clone, Copy)]
pub(crate) struct Sonda {
    /// onde a pessoa clicou: refazer a conta com outra malha lê o mesmo lugar
    ponto: [f64; 3],
    pub lida: Leitura,
}

#[derive(Default)]
pub(crate) struct Sondas {
    /// o clique no 3D vira ponto de leitura
    pub ligada: bool,
    pub pontos: Vec<Sonda>,
    /// distância desde o penúltimo ponto e a leitura; vazio com menos de dois pontos
    pub reta: Vec<(f64, Option<Leitura>)>,
}

/// O que o mapa escolhido mostra num ponto.
pub(crate) struct Grandeza<'a> {
    pub valor: &'a dyn Fn(&Leitura) -> f64,
    pub texto: &'a dyn Fn(f64) -> String,
    pub titulo: &'a str,
}

impl Sondas {
    pub fn acrescentar(&mut self, r: &Resultado, p: [f64; 3]) {
        if self.pontos.len() >= MAXIMO {
            return;
        }
        if let Some(lida) = em(r, p) {
            self.pontos.push(Sonda { ponto: p, lida });
            self.tracar(r);
        }
    }

    pub fn cheia(&self) -> bool {
        self.pontos.len() >= MAXIMO
    }

    /// Lê os mesmos lugares num resultado novo.
    pub fn refazer(&mut self, r: &Resultado) {
        self.pontos.retain_mut(|s| match em(r, s.ponto) {
            Some(l) => {
                s.lida = l;
                true
            }
            None => false,
        });
        self.tracar(r);
    }

    fn tracar(&mut self, r: &Resultado) {
        self.reta = match self.pontos[..] {
            [.., a, b] => {
                let d = (0..3).map(|k| (a.lida.pos[k] - b.lida.pos[k]).powi(2)).sum::<f64>().sqrt();
                if d > 1e-6 { linha(r, a.lida.pos, b.lida.pos, PASSOS, 0.02 * d) } else { vec![] }
            }
            _ => vec![],
        };
    }

    /// Tabela para colar na planilha: os pontos e depois a reta.
    pub fn tabela(&self, escoamento: f64) -> String {
        let n = |v: f64| crate::app::loc(format!("{v:.4}"));
        let cab = [tr("Ponto"), "X (mm)", "Y (mm)", "Z (mm)", tr("Tensão (MPa)"), tr("Deslocamento (mm)"), tr("Fator de segurança")].join("\t");
        let fim = |l: &Leitura| format!("{}\t{}\t{}\t{}\t{}\t{}", n(l.pos[0]), n(l.pos[1]), n(l.pos[2]), n(l.vm), n(l.deslocamento()), n(escoamento / l.vm.max(1e-9)));
        let mut s = cab.clone();
        for (i, p) in self.pontos.iter().enumerate() {
            s += &format!("\n{}\t{}", i + 1, fim(&p.lida));
        }
        if !self.reta.is_empty() {
            s += &format!("\n\n{}\t{cab}", tr("Distância (mm)"));
            for (i, (d, l)) in self.reta.iter().enumerate() {
                s += &format!("\n{}\t{}\t{}", n(*d), i + 1, l.as_ref().map_or(String::new(), fim));
            }
        }
        s
    }

    pub fn painel(&mut self, ui: &mut egui::Ui, r: &Resultado, escoamento: f64, g: &Grandeza) {
        ui.checkbox(&mut self.ligada, tr("Ler valores no 3D")).on_hover_text(tr("Clique na peça para ler a tensão, o deslocamento e o fator naquele ponto. A deformada para enquanto você escolhe, para o clique cair no lugar certo."));
        if self.ligada {
            fraco(ui, tr(if self.cheia() { "Já são 12 pontos: tire um para marcar outro." } else if self.pontos.is_empty() { "Clique num ponto da peça." } else { "Clique em outro ponto para ver o gráfico entre os dois últimos." }));
        }
        if self.pontos.is_empty() {
            return;
        }
        let mut tirar = None;
        egui::Grid::new("sim_sondas").num_columns(5).spacing([10., 2.]).striped(true).show(ui, |ui| {
            for t in ["Ponto", "Tensão (MPa)", "Deslocamento (mm)", "Fator de segurança", ""] {
                fraco(ui, if t.is_empty() { "" } else { tr(t) });
            }
            ui.end_row();
            for (i, s) in self.pontos.iter().enumerate() {
                let l = &s.lida;
                ui.label((i + 1).to_string()).on_hover_text(l.pos.map(|v| crate::app::fmt((v * 100.).round() / 100.)).join("; "));
                ui.label(n3(l.vm));
                ui.label(n3(l.deslocamento()));
                ui.label(texto_fator(escoamento / l.vm.max(1e-9)));
                if ui.small_button("×").on_hover_text(tr("Tira este ponto.")).clicked() {
                    tirar = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = tirar {
            self.pontos.remove(i);
            self.tracar(r);
        }
        if !self.reta.is_empty() {
            fraco(ui, format!("{} {} → {}: {}", tr("Do ponto"), self.pontos.len() - 1, self.pontos.len(), g.titulo));
            self.grafico(ui, g);
            if self.reta.iter().any(|x| x.1.is_none()) {
                fraco(ui, tr("Onde a linha falha, a reta entre os pontos sai da superfície da peça."));
            }
        }
        ui.horizontal(|ui| {
            if ui.button(tr("Copiar valores")).on_hover_text(tr("Copia os pontos e a reta para colar numa planilha.")).clicked() {
                ui.ctx().copy_text(self.tabela(escoamento));
            }
            if ui.button(tr("Tirar os pontos")).on_hover_text(tr("Apaga todos os pontos de leitura.")).clicked() {
                self.pontos.clear();
                self.reta.clear();
            }
        });
    }

    fn grafico(&self, ui: &mut egui::Ui, g: &Grandeza) {
        let (caixa, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 96.), egui::Sense::hover());
        let v: Vec<(f64, Option<f64>)> = self.reta.iter().map(|(d, l)| (*d, l.as_ref().map(|l| (g.valor)(l)))).collect();
        let total = v.last().map_or(1., |x| x.0).max(1e-9);
        let topo = v.iter().filter_map(|x| x.1).fold(0., f64::max).max(1e-12);
        let area = Rect::from_min_max(caixa.min + egui::vec2(4., 14.), caixa.max - egui::vec2(4., 16.));
        let p = ui.painter_at(caixa);
        let traco = Stroke::new(1., ui.visuals().weak_text_color());
        p.line_segment([area.left_bottom(), area.right_bottom()], traco);
        p.line_segment([area.left_top(), area.left_bottom()], traco);
        let em_tela = |d: f64, y: f64| egui::pos2(area.left() + area.width() * (d / total) as f32, area.bottom() - area.height() * (y / topo) as f32);
        for trecho in v.split(|x| x.1.is_none()) {
            let pts: Vec<Pos2> = trecho.iter().filter_map(|(d, y)| Some(em_tela(*d, (*y)?))).collect();
            if pts.len() > 1 {
                p.add(egui::Shape::line(pts, Stroke::new(2., crate::theme::accent(ui.visuals()))));
            }
        }
        let (fonte, cor) = (egui::TextStyle::Small.resolve(ui.style()), ui.visuals().text_color());
        p.text(caixa.left_top() + egui::vec2(6., 0.), egui::Align2::LEFT_TOP, format!("{} {}", tr("máx."), (g.texto)(topo)), fonte.clone(), cor);
        p.text(area.left_bottom() + egui::vec2(0., 2.), egui::Align2::LEFT_TOP, "0", fonte.clone(), cor);
        p.text(area.right_bottom() + egui::vec2(0., 2.), egui::Align2::RIGHT_TOP, format!("{} mm", n3(total)), fonte.clone(), cor);
        // valor embaixo do cursor
        if let Some(q) = resp.hover_pos() {
            let i = ((q.x - area.left()) / area.width().max(1.) * (v.len() - 1) as f32).round().clamp(0., (v.len() - 1) as f32) as usize;
            if let (d, Some(y)) = v[i] {
                let at = em_tela(d, y);
                p.circle_filled(at, 3.5, crate::theme::accent(ui.visuals()));
                resp.on_hover_text(format!("{} mm: {}", n3(d), (g.texto)(y)));
            }
        }
    }

    /// Os pontos numerados no 3D. `onde` devolve a posição mostrada de um vértice do resultado.
    pub fn overlay(&self, ui: &egui::Ui, p: &egui::Painter, rect: Rect, cam: &Camera, onde: &dyn Fn(usize) -> [f32; 3], g: &Grandeza) {
        for (i, s) in self.pontos.iter().enumerate() {
            let l = &s.lida;
            let q = (0..3).fold(Vec3::ZERO, |a, j| a + Vec3::from(onde(l.vertices[j] as usize)) * l.pesos[j] as f32);
            if let Some(at) = cam.project(rect, q) {
                balao(p, ui, at, &format!("{}: {}", i + 1, (g.texto)((g.valor)(l))), crate::theme::accent(ui.visuals()));
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Um triângulo de 10 mm em Z = 0 com tensão 10·X e deslocamento 0,1 em Z.
    fn campo(fator: f32) -> Resultado {
        Resultado { pos: vec![[0., 0., 0.], [10., 0., 0.], [0., 10., 0.]], nrm: vec![[0., 0., 1.]; 3], desloc: vec![[0., 0., 0.1]; 3], vm: vec![0., 100. * fator, 0.], tri: vec![[0, 1, 2]], ..Default::default() }
    }

    #[test]
    fn pontos_leem_o_mesmo_lugar_no_resultado_novo() {
        let mut s = Sondas::default();
        s.acrescentar(&campo(1.), [2., 1., 0.]);
        assert!(s.reta.is_empty());
        s.acrescentar(&campo(1.), [6., 1., 0.]);
        assert!((s.pontos[0].lida.vm - 20.).abs() < 1e-4 && (s.pontos[1].lida.vm - 60.).abs() < 1e-4);
        assert_eq!(s.reta.len(), PASSOS);
        // meio da reta: X = 4
        assert!((s.reta[30].1.unwrap().vm - 40.).abs() < 1e-4 && (s.reta[60].0 - 4.).abs() < 1e-6);
        s.refazer(&campo(2.));
        assert!((s.pontos[1].lida.vm - 120.).abs() < 1e-4);
        for _ in 0..20 {
            s.acrescentar(&campo(1.), [1., 1., 0.]);
        }
        assert!(s.cheia() && s.pontos.len() == MAXIMO);
    }

    #[test]
    fn tabela_traz_pontos_e_reta() {
        let mut s = Sondas::default();
        s.acrescentar(&campo(1.), [2., 1., 0.]);
        s.acrescentar(&campo(1.), [6., 1., 0.]);
        let t = s.tabela(200.).replace(',', ".");
        // tensão 20 com escoamento 200: fator 10
        assert!(t.lines().nth(1).unwrap().ends_with("20.0000\t0.1000\t10.0000"), "{t}");
        // cabeçalho, 2 pontos, linha vazia, cabeçalho e a reta
        assert_eq!(t.lines().count(), 3 + 2 + PASSOS);
    }
}
