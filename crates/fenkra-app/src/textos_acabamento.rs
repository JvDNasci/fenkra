// SPDX-License-Identifier: LGPL-2.1-or-later
//! Textos das opções de luz, brilho, realce e dicas (B598, B605).

pub static TEXTOS: &[(&str, &str)] = &[
    ("Luz do 3D", "3D light"),
    ("força da luz", "light strength"),
    ("Quanto a luz principal clareia a peça. Exemplo: 1,3 para um visual mais aberto.", "How much the key light brightens the part. Example: 1.3 for a brighter look."),
    ("de que lado (graus)", "from which side (degrees)"),
    ("Negativo: a luz vem da esquerda. Exemplo: -45.", "Negative: light comes from the left. Example: -45."),
    ("altura da luz (graus)", "light height (degrees)"),
    ("Quanto a luz vem de cima. Exemplo: 40.", "How much the light comes from above. Example: 40."),
    ("luz de ambiente", "ambient light"),
    ("Clareia as faces na sombra. Exemplo: 1,2.", "Brightens faces in shadow. Example: 1.2."),
    ("O degradê e as cores do fundo são escolhidos à parte. Uma cena de apresentação na peça tem a luz própria dela.", "Background gradient and colors are chosen separately. A presentation scene in the part has its own light."),
    ("Sob o mouse", "Under the mouse"),
    ("brilho que acompanha o mouse", "glow that follows the mouse"),
    ("Zero desliga. Fica atrás dos textos.", "Zero turns it off. It stays behind text."),
    ("realce no botão, campo ou linha sob o mouse", "highlight the button, field or row under the mouse"),
    ("Dicas", "Tooltips"),
    ("mostrar dicas", "show tooltips"),
    ("mostrar a tecla de atalho nas dicas e menus", "show the shortcut key in tooltips and menus"),
    ("Restaurar luz e acabamento", "Restore light and finish"),
    ("Aparência do 3D", "3D appearance"),
];
