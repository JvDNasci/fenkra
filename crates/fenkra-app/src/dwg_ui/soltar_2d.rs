// SPDX-License-Identifier: LGPL-2.1-or-later
//! DXF ou DWG solto sobre a folha.

use super::*;

/// Devolve o erro a mostrar, se houve.
pub fn soltar_2d(st: &mut DwgState, caminho: &std::path::Path, carimbo: bool) -> Option<String> {
    if carimbo {
        // abre a conferência do carimbo, que se cancela se não era isso
        carimbo_ui::importar_arquivo(st, caminho);
        return None;
    }
    match fenkra_conversor::folha::ler_2d(caminho) {
        Ok((des, _)) => {
            let folha = st.sheet;
            fenkra_conversor::folha::importar_na_folha(&mut st.d, folha, &des);
            st.items = None;
            None
        }
        Err(e) => Some(format!("{}: {e}", tr("Não importou o desenho"))),
    }
}
