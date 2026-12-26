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
    // selecionar por tamanho e inverter
    ("Selecionar por tamanho", "Select by size"),
    ("Selecionar por tamanho…", "Select by size…"),
    ("Inverter a seleção", "Invert selection"),
    ("Até", "Up to"),
    ("Maior lado da caixa que envolve a peça. Exemplo: até 10 mm pega os parafusos pequenos.", "Longest side of the box around the part. Example: up to 10 mm picks the small screws."),
    ("Escolha antes um corpo ou uma face: inverter troca pelo que não está escolhido.", "First choose a body or a face: invert swaps it for what is not selected."),
    // busca de comandos
    ("Volta a câmera para onde estava.", "Takes the camera back to where it was."),
    ("Avança no histórico da câmera.", "Goes forward in the camera history."),
    ("Arraste um retângulo e ele enche a vista.", "Drag a rectangle and it fills the view."),
    ("Escolhe os corpos ou peças até um tamanho, ou a partir dele.", "Selects bodies or parts up to a size, or from it."),
    ("Troca o que está escolhido pelo que não está.", "Swaps what is selected for what is not."),
    ("Usados há pouco", "Recently used"),
    ("Mostra o botão na barra, por alguns segundos.", "Shows the button in the toolbar for a few seconds."),
    ("Conclua o que está aberto para trocar de bancada.", "Finish what is open to change workbench."),
    // copiar a imagem da vista
    ("Copiar a imagem da vista", "Copy view image"),
    ("Copiar a imagem da vista   Alt+I", "Copy view image   Alt+I"),
    ("Copiar a imagem com fundo transparente", "Copy image with transparent background"),
    ("Imagem da vista copiada. Cole com Ctrl+V.", "View image copied. Paste with Ctrl+V."),
    ("Não foi possível copiar a imagem da vista:", "Could not copy the view image:"),
    ("Abra uma peça ou montagem: a folha de desenho sai por Exportar.", "Open a part or assembly: the drawing sheet goes out through Export."),
    ("Põe a imagem na área de transferência, com o fundo do tema.", "Puts the image on the clipboard, with the theme background."),
    ("Só o modelo, para colar sobre qualquer fundo.", "Only the model, to paste over any background."),
    // tema do sistema
    ("Seguir o claro ou escuro do sistema", "Follow the system light or dark mode"),
    ("O tema troca junto com o sistema. Clique numa miniatura clara e numa escura para escolher os dois.", "The theme changes with the system. Click a light and a dark thumbnail to choose both."),
    ("No claro", "In light"),
    ("No escuro", "In dark"),
    // planos a mais no corte 3D
    ("Edita este plano. A seta dele fica mais forte no 3D.", "Edits this plane. Its arrow is stronger in 3D."),
    ("Mais um plano", "Add a plane"),
    ("Corta também por outro plano, até três.", "Also cuts with another plane, up to three."),
    ("Tirar este", "Remove this one"),
    ("Quarto de corte", "Quarter section"),
    ("Dois planos em pé pelo meio: tira só o canto virado para você.", "Two upright planes through the middle: removes only the corner facing you."),
    ("Só o canto entre os planos", "Only the corner between planes"),
    ("Tira apenas o que todos os planos cortam. Desligado, cada plano tira o seu lado.", "Removes only what all planes cut. Off, each plane removes its own side."),
    // ADR 0158: o fluxo do painel de comando
    ("Falta escolher", "Still to choose"),
    ("Corrija o que a mensagem diz, ou cancele com Esc.", "Fix what the message says, or cancel with Esc."),
    ("Enter conclui. Para somar mais, clique no 3D:", "Enter finishes. To add more, click in 3D:"),
    ("Confira a prévia. Enter conclui, Esc cancela.", "Check the preview. Enter finishes, Esc cancels."),
    ("Falta escolher a peça.", "Choose the part."),
    ("Falta escolher o plano.", "Choose the plane."),
    ("Falta escolher a direção ou o eixo.", "Choose the direction or axis."),
    ("Falta escolher ao menos um furo.", "Choose at least one hole."),
    ("Faltam escolhas, ou a prévia não coube. Veja as caixas abaixo.", "Something is still to choose, or the preview did not fit. See the boxes below."),
    // ADR 0158: próximo passo
    ("Fazer a aula", "Take the lesson"),
    ("Sugerir o próximo passo", "Suggest the next step"),
    ("Na barra de baixo, depois de cada comando e em arquivo vazio.", "In the bottom bar, after each command and in an empty file."),
    ("Próximos comandos mais prováveis no fluxo da bancada. Desligue em Configurações, Aparência, Dicas.", "Most likely next commands in the workbench flow. Turn off in Settings, Appearance, Tips."),
];
