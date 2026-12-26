// SPDX-License-Identifier: LGPL-2.1-or-later
//! Apoio da busca de comandos (Ctrl+K): ações de vista que não têm botão na barra, a tecla de cada
//! comando, onde fica o botão e os comandos usados há pouco nesta sessão.

use crate::keymap::{KeyAction, Keymap};
use crate::settings::{Bench, Group};
use crate::toolbar::{self, Act, Entry, Item};

/// Quantos comandos usados há pouco aparecem com a busca vazia.
const RECENTES: usize = 6;

const fn it(icon: &'static str, name: &'static str, brief: &'static str, act: Act) -> Item {
    Item { icon, name, brief, advanced: "", act }
}

/// Ações sem botão próprio: ficam nos menus, e a busca também as acha.
pub static EXTRAS: &[(Item, Option<KeyAction>)] = &[
    (it("vista_iso", "Vista anterior", "Volta a câmera para onde estava.", Act::Historico(false)), Some(KeyAction::VistaAnterior)),
    (it("vista_iso", "Próxima vista", "Avança no histórico da câmera.", Act::Historico(true)), Some(KeyAction::VistaProxima)),
    (it("zoom_selecao", "Zoom por janela", "Arraste um retângulo e ele enche a vista.", Act::ZoomJanela), Some(KeyAction::ZoomJanela)),
    (it("vista_iso", "Copiar a imagem da vista", "Põe a imagem na área de transferência, com o fundo do tema.", Act::CopiarVista(false)), Some(KeyAction::CopiarVista)),
    (it("vista_iso", "Copiar a imagem com fundo transparente", "Só o modelo, para colar sobre qualquer fundo.", Act::CopiarVista(true)), None),
    (it("sk_selecionar", "Selecionar por tamanho", "Escolhe os corpos ou peças até um tamanho, ou a partir dele.", Act::SelTamanho), None),
    (it("sk_selecionar", "Inverter a seleção", "Troca o que está escolhido pelo que não está.", Act::InverterSelecao), None),
];

/// Tecla que dispara a ação no mapa de agora.
pub fn atalho(km: &Keymap, i: &Item) -> Option<String> {
    let tecla = match EXTRAS.iter().find(|x| x.0.act == i.act) {
        Some(x) => x.1?,
        // o ícone se repete entre variações: a tecla é da primeira, a que dá nome ao atalho
        None => {
            let dono = crate::ajuda_cmd::catalogo().iter().find(|c| c.icon == i.icon)?;
            if dono.act != i.act {
                return None;
            }
            crate::ajuda_cmd::ATALHOS.iter().find(|x| x.0 == i.icon)?.1
        }
    };
    km.binding(tecla).map(|b| b.text())
}

thread_local! {
    /// Grupo de cada ação, montado uma vez: a barra é fixa em tempo de compilação.
    static LUGARES: Vec<(Act, Group)> = Group::ALL
        .into_iter()
        .flat_map(|g| toolbar::entries(g).into_iter().map(move |e| (g, e)))
        .flat_map(|(g, e)| match e {
            Entry::One(i) => vec![(i.act, g)],
            Entry::Family(_, v) => v.into_iter().map(|i| (i.act, g)).collect(),
        })
        .collect();
}

/// Bancada e grupo do botão: na bancada aberta, se ele estiver nela; senão, na primeira que o tem.
pub fn lugar(act: Act, atual: Bench) -> Option<(Bench, Group)> {
    LUGARES.with(|l| {
        let grupos = || l.iter().filter(|x| x.0 == act).map(|x| x.1);
        let aqui = grupos().find(|g| g.in_bench(atual)).map(|g| (atual, g));
        aqui.or_else(|| crate::app::BANCADAS.iter().find_map(|b| grupos().find(|g| g.in_bench(b.0)).map(|g| (b.0, g))))
    })
}

/// "Bancada › Grupo", ou só o grupo na bancada aberta.
pub fn nome_do_lugar(l: (Bench, Group), atual: Bench) -> String {
    let banc = crate::app::BANCADAS.iter().find(|b| b.0 == l.0).map_or("", |b| b.2);
    if l.0 == atual { l.1.label().to_string() } else { format!("{} › {}", crate::i18n::tr(banc), l.1.label()) }
}

/// Últimas ações usadas, da mais nova para a mais antiga, sem repetir.
#[derive(Default)]
pub struct Recentes(Vec<Act>);

impl Recentes {
    /// Só entra o que a busca sabe mostrar.
    pub fn usou(&mut self, a: Act) {
        if item(a).is_none() {
            return;
        }
        self.0.retain(|x| *x != a);
        self.0.insert(0, a);
        self.0.truncate(RECENTES);
    }

    pub fn itens(&self) -> Vec<Item> {
        self.0.iter().filter_map(|a| item(*a)).collect()
    }
}

fn item(a: Act) -> Option<Item> {
    crate::ajuda_cmd::catalogo().iter().chain(EXTRAS.iter().map(|x| &x.0)).find(|i| i.act == a).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ajuda_cmd::buscar;
    use crate::app::Cmd;

    #[test]
    fn a_busca_acha_as_acoes_sem_botao_e_continua_achando_os_comandos() {
        assert_eq!(buscar("vista anterior", 3)[0].act, Act::Historico(false));
        assert!(buscar("inverter selecao", 5).iter().any(|i| i.act == Act::InverterSelecao));
        assert_eq!(buscar("extrude", 5)[0].name, "Extrusão");
        assert!(buscar("zzzzqq", 5).is_empty());
    }

    #[test]
    fn a_tecla_segue_o_mapa_e_nao_vaza_para_a_variacao() {
        let km = Keymap::default();
        let de = |a: Act| atalho(&km, &item(a).unwrap());
        assert_eq!(de(Act::Cmd(Cmd::Extrude)).as_deref(), Some("E"));
        assert_eq!(de(Act::Historico(false)).as_deref(), Some("Alt+Left"));
        assert_eq!(de(Act::InverterSelecao), None);
        assert_eq!(de(Act::Cmd(Cmd::ExtrudeMid)), None);
    }

    #[test]
    fn todo_comando_da_barra_tem_lugar_e_o_da_bancada_aberta_vem_primeiro() {
        assert_eq!(lugar(Act::Cmd(Cmd::Extrude), Bench::Solidos).map(|l| l.0), Some(Bench::Solidos));
        let (b, g) = lugar(Act::Cmd(Cmd::Extrude), Bench::Desenho).unwrap();
        assert!(b != Bench::Desenho && g.in_bench(b));
        assert_eq!(lugar(Act::Historico(true), Bench::Solidos), None, "sem botão, sem lugar");
        assert!(nome_do_lugar((Bench::Solidos, Group::Solidos), Bench::Montagem).contains('›'));
    }

    #[test]
    fn recentes_sem_repetir_do_mais_novo_ao_mais_antigo() {
        let mut r = Recentes::default();
        for a in [Act::Fit, Act::ZoomJanela, Act::Fit, Act::ClearPicks] {
            r.usou(a);
        }
        let v: Vec<Act> = r.itens().iter().map(|i| i.act).collect();
        assert_eq!(v.iter().filter(|a| **a == Act::Fit).count(), 1);
        assert!(v.contains(&Act::ZoomJanela) && v.len() <= RECENTES);
        assert!(v.iter().position(|a| *a == Act::Fit) < v.iter().position(|a| *a == Act::ZoomJanela));
    }

    #[test]
    fn textos_com_traducao_e_icone() {
        for (i, _) in EXTRAS {
            assert!(crate::i18n::tem_traducao(i.name), "{}", i.name);
            assert!(crate::i18n::tem_traducao(i.brief), "{}", i.brief);
            assert!(crate::ajuda_cmd::catalogo().iter().any(|c| c.icon == i.icon), "{}", i.icon);
        }
        for t in ["Usados há pouco", "Mostra o botão na barra, por alguns segundos.", "Conclua o que está aberto para trocar de bancada."] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
    }
}
