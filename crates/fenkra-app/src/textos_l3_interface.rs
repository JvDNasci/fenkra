// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções de isolar, vistas, medida rápida, seleção e corte com mais planos.

pub static TEXTOS: &[(&str, &str)] = &[
    // isolar na montagem
    ("Isolado:", "Isolated:"),
    ("componentes", "components"),
    ("Resto translúcido", "Translucent rest"),
    ("Sair do isolamento", "Exit isolation"),
    ("Clicar em outra peça não muda o que está isolado.", "Clicking another part does not change what is isolated."),
    ("Mostra as outras peças ao fundo, quase transparentes, em vez de escondê-las.", "Shows the other parts in the background, almost transparent, instead of hiding them."),
    // vista anterior e próxima, zoom por janela
    ("Navegar", "Navigate"),
    ("Vista anterior", "Previous view"),
    ("Próxima vista", "Next view"),
    ("Vista anterior   Alt+Left", "Previous view   Alt+Left"),
    ("Próxima vista   Alt+Right", "Next view   Alt+Right"),
    ("Não há vista anterior.", "There is no previous view."),
    ("Não há vista seguinte.", "There is no next view."),
    ("Zoom por janela", "Zoom window"),
    ("Zoom por janela   Alt+Z", "Zoom window   Alt+Z"),
    ("Zoom por janela: arraste um retângulo", "Zoom window: drag a rectangle"),
    // medida rápida
    ("Distância: use o Medir", "Distance: use Measure"),
    ("Medida do que está selecionado. Clique para copiar.", "Measure of the selection. Click to copy."),
    // selecionar outro em lista
    ("Selecionar outro…", "Select another…"),
    ("Sob o cursor, do mais próximo ao mais distante", "Under the cursor, from nearest to farthest"),
];
