// SPDX-License-Identifier: LGPL-2.1-or-later
//! Tema que segue o claro ou escuro do sistema: opção desligada de fábrica. Com ela ligada, há um
//! tema para cada modo e a troca acontece só quando o sistema (ou a escolha) muda.

use crate::settings::{Settings, Theme};
use eframe::egui::{self, SystemTheme, ViewportCommand};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TemaSistema {
    pub ligado: bool,
    /// nome do tema de cada modo
    pub claro: String,
    pub escuro: String,
}

impl Default for TemaSistema {
    fn default() -> Self {
        TemaSistema { ligado: false, claro: crate::theme::PADRAO.into(), escuro: "Prancheta Noturna".into() }
    }
}

impl TemaSistema {
    /// Tema clicado passa a valer para o modo dele.
    pub fn escolher(&mut self, def: &crate::theme::ThemeDef) {
        *(if def.dark { &mut self.escuro } else { &mut self.claro }) = def.name.clone();
    }
}

/// Põe o tema nas preferências, com o fundo da vista dele.
pub fn por(s: &mut Settings, def: &crate::theme::ThemeDef) {
    s.theme_name = def.name.clone();
    s.theme = if def.dark { Theme::Escuro } else { Theme::Claro };
    s.bg_top = def.bg_top;
    s.bg_bottom = def.bg_bottom;
    s.menu_theme = 4;
}

/// Acerta o tema pelo modo do sistema. Tema apagado da pasta, ou sistema que não informa o modo, deixa
/// tudo como está.
fn acertar(s: &mut Settings, escuro: Option<bool>) {
    let Some(escuro) = escuro.filter(|_| s.tema_sistema.ligado) else { return };
    let nome = if escuro { &s.tema_sistema.escuro } else { &s.tema_sistema.claro };
    if *nome == s.theme_name {
        return;
    }
    if let Some(def) = crate::theme::find(nome) {
        por(s, &def);
    }
}

/// Roda a cada quadro e só age quando algo mudou.
pub fn seguir(ctx: &egui::Context, s: &mut Settings) {
    type Visto = Option<(TemaSistema, Option<bool>)>;
    let id = egui::Id::new("tema_do_sistema");
    let antes: Visto = ctx.data(|d| d.get_temp::<Visto>(id)).flatten();
    let escuro = ctx.system_theme().map(|t| t == egui::Theme::Dark);
    if antes.as_ref().is_some_and(|a| a.0 == s.tema_sistema && a.1 == escuro) || (antes.is_none() && !s.tema_sistema.ligado) {
        return;
    }
    // com a janela presa num modo, o Windows deixa de avisar quando o sistema muda: ao seguir, a barra de
    // título volta a ser a do sistema; ao parar, volta a acompanhar o tema escolhido
    if antes.as_ref().map(|a| a.0.ligado) != Some(s.tema_sistema.ligado) {
        ctx.options_mut(|o| o.sync_window_theme = !s.tema_sistema.ligado);
        let janela = match (s.tema_sistema.ligado, s.theme) {
            (true, _) => SystemTheme::SystemDefault,
            (false, Theme::Escuro) => SystemTheme::Dark,
            (false, Theme::Claro) => SystemTheme::Light,
        };
        ctx.send_viewport_cmd(ViewportCommand::SetTheme(janela));
    }
    // a captura com tema pedido fica nele
    if std::env::var_os("FENKRA_DEMO_TEMA").is_none() {
        acertar(s, escuro);
    }
    ctx.data_mut(|d| d.insert_temp::<Visto>(id, Some((s.tema_sistema.clone(), escuro))));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desligado_nao_muda_nada_e_e_o_padrao() {
        let mut s = Settings::default();
        assert!(!s.tema_sistema.ligado);
        let antes = s.clone();
        acertar(&mut s, Some(true));
        assert_eq!(s, antes);
        // preferências antigas, sem a chave, abrem desligadas
        let velho: Settings = serde_json::from_str(r#"{"theme_name":"Escuro"}"#).unwrap();
        assert_eq!(velho.tema_sistema, TemaSistema::default());
    }

    #[test]
    fn segue_o_sistema_e_guarda_um_tema_por_modo() {
        let mut s = Settings::default();
        s.tema_sistema.ligado = true;
        acertar(&mut s, Some(true));
        assert_eq!((s.theme_name.as_str(), s.theme), ("Prancheta Noturna", Theme::Escuro));
        acertar(&mut s, Some(false));
        assert_eq!((s.theme_name.as_str(), s.theme), (crate::theme::PADRAO, Theme::Claro));
        // escolher um tema claro troca só o do modo claro
        s.tema_sistema.escolher(&crate::theme::find("Claro").unwrap());
        assert_eq!(s.tema_sistema.escuro, "Prancheta Noturna");
        acertar(&mut s, Some(false));
        assert_eq!(s.theme_name, "Claro");
        // sem informação do sistema, ou com o tema apagado, fica o de agora
        let antes = s.theme_name.clone();
        acertar(&mut s, None);
        s.tema_sistema.escuro = "não existe".into();
        acertar(&mut s, Some(true));
        assert_eq!(s.theme_name, antes);
    }

    #[test]
    fn os_temas_de_fabrica_de_cada_modo_existem() {
        let t = TemaSistema::default();
        assert!(!crate::theme::find(&t.claro).unwrap().dark && crate::theme::find(&t.escuro).unwrap().dark);
    }

    #[test]
    fn a_troca_chega_pelo_contexto() {
        let ctx = egui::Context::default();
        let mut s = Settings::default();
        s.tema_sistema.ligado = true;
        for (sistema, nome) in [(egui::Theme::Dark, "Prancheta Noturna"), (egui::Theme::Light, crate::theme::PADRAO)] {
            let entrada = egui::RawInput { system_theme: Some(sistema), ..Default::default() };
            let mut saida = ctx.run_ui(entrada, |ui| seguir(ui.ctx(), &mut s));
            saida.textures_delta.clear();
            assert_eq!(s.theme_name, nome);
        }
    }

    #[test]
    fn textos_com_traducao() {
        for t in ["Seguir o claro ou escuro do sistema", "O tema troca junto com o sistema. Clique numa miniatura clara e numa escura para escolher os dois.", "No claro", "No escuro"] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
    }
}
