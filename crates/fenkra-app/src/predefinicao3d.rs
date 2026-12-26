// SPDX-License-Identifier: LGPL-2.1-or-later
//! B609: predefinições do acabamento do 3D (luz, sombra, reflexo e linhas) num clique. Cada ajuste
//! continua à mão logo abaixo nas Opções.

use crate::render_efeitos::{Efeitos, Nivel};
use crate::settings::Settings;
use eframe::egui_wgpu::wgpu;
use fenkra_core::linhas_cfg::{EstiloLinhas, PredefinidoLinhas};
use std::cell::RefCell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Predefinicao3d {
    Tecnico,
    Estudio,
    Metal,
    Apresentacao,
}

impl Predefinicao3d {
    pub const TODAS: [Predefinicao3d; 4] = [Self::Tecnico, Self::Estudio, Self::Metal, Self::Apresentacao];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Tecnico => "Técnico",
            Self::Estudio => "Estúdio",
            Self::Metal => "Metal",
            Self::Apresentacao => "Apresentação",
        }
    }

    pub fn aplicar(self, s: &mut Settings) {
        // força, altura e ambiente da luz; nível, sombra e reflexo; estilo das linhas
        let (forca, altura, ambiente, nivel, sombra, pbr, linhas) = match self {
            Self::Tecnico => (0.9, 37.5, 1.3, Nivel::Equilibrado, false, false, PredefinidoLinhas::Tecnico),
            Self::Estudio => (1.0, 37.5, 1.0, Nivel::Equilibrado, true, true, PredefinidoLinhas::Classico),
            Self::Metal => (1.2, 45., 0.85, Nivel::Alto, true, true, PredefinidoLinhas::Fino),
            Self::Apresentacao => (1.1, 50., 1.05, Nivel::Alto, true, true, PredefinidoLinhas::Apresentacao),
        };
        s.acabamento.luz_forca = forca;
        s.acabamento.luz_altura = altura;
        s.acabamento.luz_ambiente = ambiente;
        s.acabamento.luz_giro = -45.;
        s.graficos.iluminacao_realista = true;
        let e = &mut s.graficos.efeitos;
        (e.nivel, e.sombra, e.oclusao, e.pbr, e.escolhidos) = (nivel, sombra, true, pbr, true);
        s.linhas = linhas.estilo();
    }

    /// Escolha automática pelo tipo da placa: a dedicada aguenta a Apresentação; as outras ficam com o
    /// Estúdio; por software, o Técnico sem sombra nem oclusão.
    pub fn pela_placa(s: &mut Settings, placa: Option<wgpu::DeviceType>) {
        match placa {
            Some(wgpu::DeviceType::DiscreteGpu) => Self::Apresentacao.aplicar(s),
            Some(wgpu::DeviceType::Cpu) => {
                Self::Tecnico.aplicar(s);
                s.graficos.efeitos = Efeitos { escolhidos: true, ..Efeitos::DESLIGADOS };
            }
            _ => Self::Estudio.aplicar(s),
        }
    }

    /// A predefinição em uso; `None` depois de um ajuste à mão.
    pub fn de(s: &Settings) -> Option<Self> {
        Self::TODAS.into_iter().find(|p| {
            let mut t = s.clone();
            p.aplicar(&mut t);
            t.acabamento == s.acabamento && t.graficos.efeitos == s.graficos.efeitos && t.graficos.iluminacao_realista == s.graficos.iluminacao_realista && t.linhas == s.linhas
        })
    }
}

/// O que uma predefinição muda, para comparar antes e depois.
#[derive(Clone, PartialEq)]
struct Aspecto {
    luz: [f32; 4],
    realista: bool,
    efeitos: Efeitos,
    linhas: EstiloLinhas,
}

fn aspecto(s: &Settings) -> Aspecto {
    let a = &s.acabamento;
    Aspecto { luz: [a.luz_forca, a.luz_giro, a.luz_altura, a.luz_ambiente], realista: s.graficos.iluminacao_realista, efeitos: s.graficos.efeitos, linhas: s.linhas }
}

thread_local! {
    /// o outro lado da comparação, e se a vista mostra agora o de antes
    static OUTRO: RefCell<Option<(Aspecto, bool)>> = const { RefCell::new(None) };
}

/// Guarda o 3D de agora como o "antes" da próxima escolha.
pub fn lembrar(s: &Settings) {
    OUTRO.with(|o| *o.borrow_mut() = Some((aspecto(s), false)));
}

/// `Some(true)` se a vista mostra o de antes; `None` se não há o que comparar.
pub fn comparando(s: &Settings) -> Option<bool> {
    OUTRO.with(|o| o.borrow().as_ref().filter(|x| x.0 != aspecto(s)).map(|x| x.1))
}

/// Troca o 3D de agora pelo outro lado.
pub fn trocar(s: &mut Settings) {
    OUTRO.with(|o| {
        if let Some((a, antes)) = o.borrow_mut().as_mut() {
            let agora = aspecto(s);
            let k = &mut s.acabamento;
            [k.luz_forca, k.luz_giro, k.luz_altura, k.luz_ambiente] = a.luz;
            s.graficos.iluminacao_realista = a.realista;
            s.graficos.efeitos = a.efeitos;
            s.linhas = a.linhas;
            *a = agora;
            *antes = !*antes;
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn automatico_segue_a_placa_e_a_comparacao_vai_e_volta() {
        use wgpu::DeviceType::*;
        let mut s = Settings::default();
        s.acabamento.luz_forca = 0.42;
        let antes = aspecto(&s);
        lembrar(&s);
        assert_eq!(comparando(&s), None, "nada mudou ainda");
        Predefinicao3d::pela_placa(&mut s, Some(DiscreteGpu));
        assert_eq!(Predefinicao3d::de(&s), Some(Predefinicao3d::Apresentacao));
        let depois = aspecto(&s);
        assert_eq!(comparando(&s), Some(false));
        trocar(&mut s);
        assert!(aspecto(&s) == antes && comparando(&s) == Some(true));
        trocar(&mut s);
        assert!(aspecto(&s) == depois && comparando(&s) == Some(false));
        Predefinicao3d::pela_placa(&mut s, Some(IntegratedGpu));
        assert_eq!(Predefinicao3d::de(&s), Some(Predefinicao3d::Estudio));
        Predefinicao3d::pela_placa(&mut s, Some(Cpu));
        assert!(!s.graficos.efeitos.sombra && !s.graficos.efeitos.oclusao);
    }

    #[test]
    fn predefinicao_marca_e_o_ajuste_a_mao_desmarca() {
        for p in Predefinicao3d::TODAS {
            let mut s = Settings::default();
            p.aplicar(&mut s);
            assert_eq!(Predefinicao3d::de(&s), Some(p));
            s.acabamento.luz_forca += 0.3;
            assert_eq!(Predefinicao3d::de(&s), None);
        }
    }
}
