// SPDX-License-Identifier: LGPL-2.1-or-later
//! Desenvolvimento: `FENKRA_DEMO_PAINEL=<passos>` faz no app de verdade o que só o mouse faria com os
//! painéis: arrastar, encaixar, minimizar, fechar e redimensionar. Os passos viram eventos crus de ponteiro
//! do egui, antes de a interface os ler, e passam pelo mesmo caminho do mouse.
//!
//! Passos separados por `;`, em pontos da janela: `clique:x,y`, `arrasto:x0,y0,x1,y1` (aperta, move em
//! passos e solta) e `segura:x0,y0,x1,y1` (igual, mas deixa o botão apertado, para capturar a sombra do
//! encaixe ou um redimensionamento em andamento) e `rolar:x,y,dy` (roda do mouse sobre o ponto, `dy` em
//! pontos; negativo desce o conteúdo) e `direito:x,y` (botão direito) e `pairar:x,y` (leva o ponteiro ao ponto e para, para a dica aparecer),
//! `ctrl:x,y` e `shift:x,y` (clique com o modificador apertado) e `tecla:F2` (aperta e solta a tecla, pelo
//! nome do egui). Começam 4 s depois da abertura.

use eframe::egui::{self, Event, PointerButton, Pos2};
use std::collections::VecDeque;
use std::sync::Mutex;

/// Espera até a interface assentar, em segundos desde a abertura.
const ESPERA: f64 = 4.;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Passo {
    Clique(Pos2),
    Arrasto(Pos2, Pos2, bool),
    Rolar(Pos2, f32),
    /// só leva o ponteiro ao ponto e para ali, para a dica do botão aparecer
    Pairar(Pos2),
    /// clique com Ctrl ou Shift apertado (B368: seleção como nas peças)
    CliqueCom(Pos2, egui::Modifiers),
    /// clique com o botão direito (B597: menu do comando)
    Direito(Pos2),
    /// tecla solta (B368: F2 renomeia; Esc, Enter, Tab)
    Tecla(egui::Key),
}

fn ler(t: &str) -> Option<Vec<Passo>> {
    t.split(';').filter(|p| !p.trim().is_empty()).map(ler_passo).collect()
}

fn ler_passo(t: &str) -> Option<Passo> {
    let (nome, resto) = t.trim().split_once(':')?;
    if nome == "tecla" {
        return egui::Key::from_name(resto.trim()).map(Passo::Tecla);
    }
    let n: Vec<f32> = resto.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
    match (nome, n.as_slice()) {
        ("clique", [x, y]) => Some(Passo::Clique(egui::pos2(*x, *y))),
        ("arrasto", [a, b, c, d]) => Some(Passo::Arrasto(egui::pos2(*a, *b), egui::pos2(*c, *d), true)),
        ("direito", [x, y]) => Some(Passo::Direito(egui::pos2(*x, *y))),
        ("pairar", [x, y]) => Some(Passo::Pairar(egui::pos2(*x, *y))),
        ("ctrl", [x, y]) => Some(Passo::CliqueCom(egui::pos2(*x, *y), egui::Modifiers::COMMAND)),
        ("shift", [x, y]) => Some(Passo::CliqueCom(egui::pos2(*x, *y), egui::Modifiers::SHIFT)),
        ("rolar", [x, y, dy]) => Some(Passo::Rolar(egui::pos2(*x, *y), *dy)),
        ("segura", [a, b, c, d]) => Some(Passo::Arrasto(egui::pos2(*a, *b), egui::pos2(*c, *d), false)),
        _ => None,
    }
}

fn quadros(p: Passo) -> VecDeque<Vec<Event>> {
    let botao = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    match p {
        Passo::Pairar(q) => [vec![Event::PointerMoved(q)], vec![]].into(),
        Passo::Direito(q) => {
            let b = |pressed| Event::PointerButton { pos: q, button: PointerButton::Secondary, pressed, modifiers: Default::default() };
            [vec![Event::PointerMoved(q)], vec![b(true)], vec![b(false)], vec![]].into()
        }
        Passo::CliqueCom(q, m) => {
            let b = |pressed| Event::PointerButton { pos: q, button: PointerButton::Primary, pressed, modifiers: m };
            [vec![Event::PointerMoved(q), Event::ModifiersChanged(m)], vec![b(true)], vec![b(false)], vec![Event::ModifiersChanged(Default::default())], vec![]].into()
        }
        Passo::Tecla(k) => {
            let e = |pressed| Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
            [vec![e(true)], vec![e(false)], vec![]].into()
        }
        Passo::Clique(q) => [vec![Event::PointerMoved(q)], vec![botao(q, true)], vec![botao(q, false)], vec![]].into(),
        Passo::Rolar(q, dy) => {
            let roda = Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0., dy), modifiers: Default::default(), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown };
            [vec![Event::PointerMoved(q)], vec![roda], vec![]].into()
        }
        Passo::Arrasto(a, b, solta) => {
            let mut v: Vec<Vec<Event>> = vec![vec![Event::PointerMoved(a)], vec![botao(a, true)]];
            for k in 1..=6 {
                v.push(vec![Event::PointerMoved(a.lerp(b, k as f32 / 6.))]);
            }
            if solta {
                v.push(vec![botao(b, false)]);
                v.push(vec![]);
            }
            v.into()
        }
    }
}

struct Estado {
    passos: VecDeque<Passo>,
    agora: VecDeque<Vec<Event>>,
}

static ESTADO: Mutex<Option<Estado>> = Mutex::new(None);

/// Chamado antes de a interface ler a entrada do quadro.
pub fn eventos(raw: &mut egui::RawInput) {
    let Ok(t) = std::env::var("FENKRA_DEMO_PAINEL") else { return };
    if raw.time.unwrap_or(0.) < ESPERA {
        return;
    }
    let Ok(mut g) = ESTADO.lock() else { return };
    let e = g.get_or_insert_with(|| Estado { passos: ler(&t).unwrap_or_default().into(), agora: VecDeque::new() });
    if e.agora.is_empty() {
        if let Some(p) = e.passos.pop_front() {
            e.agora = quadros(p);
        }
    }
    raw.events.extend(e.agora.pop_front().unwrap_or_default());
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_os_passos_e_recusa_o_que_nao_entende() {
        let v = ler("clique:1,2; arrasto:0,0,9,9;segura:1,1,2,2").unwrap();
        assert_eq!(v[0], Passo::Clique(egui::pos2(1., 2.)));
        assert_eq!(v[1], Passo::Arrasto(egui::pos2(0., 0.), egui::pos2(9., 9.), true));
        assert_eq!(v[2], Passo::Arrasto(egui::pos2(1., 1.), egui::pos2(2., 2.), false));
        assert_eq!(ler("rolar:5,6,-300").unwrap()[0], Passo::Rolar(egui::pos2(5., 6.), -300.));
        assert_eq!(ler("pairar:7,8").unwrap()[0], Passo::Pairar(egui::pos2(7., 8.)));
        assert!(ler("clique:1").is_none() && ler("pulo:1,2").is_none());
        assert_eq!(ler("tecla:F2").unwrap()[0], Passo::Tecla(egui::Key::F2));
        assert_eq!(ler("ctrl:3,4").unwrap()[0], Passo::CliqueCom(egui::pos2(3., 4.), egui::Modifiers::COMMAND));
        assert!(ler("tecla:Nada").is_none());
    }

    #[test]
    fn segurar_nao_solta_o_botao() {
        let solta = |q: &VecDeque<Vec<Event>>| q.iter().flatten().any(|e| matches!(e, Event::PointerButton { pressed: false, .. }));
        assert!(!solta(&quadros(Passo::Arrasto(egui::pos2(0., 0.), egui::pos2(9., 9.), false))));
        assert!(solta(&quadros(Passo::Arrasto(egui::pos2(0., 0.), egui::pos2(9., 9.), true))));
    }
}
