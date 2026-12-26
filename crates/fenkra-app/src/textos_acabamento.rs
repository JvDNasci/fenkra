// SPDX-License-Identifier: LGPL-2.1-or-later
//! Textos das opções de luz, brilho, realce e dicas (B598, B605).

pub static TEXTOS: &[(&str, &str)] = &[
    ("Fundo que acompanha o mouse", "Background follows the mouse"),
    ("Clarão suave atrás da peça. 0 desliga. Some no alto contraste, no modo leve e em peça muito pesada.", "Soft glow behind the part. 0 turns it off. It goes away in high contrast, in lightweight mode and on very heavy parts."),
    ("A peça quase some neste fundo: escolha um tom mais claro ou mais escuro.", "The part almost disappears on this background: pick a lighter or darker tone."),
    ("O degradê e as cores do fundo são escolhidos à parte. Uma cena de apresentação na peça tem a luz própria dela.", "Background gradient and colors are chosen separately. A presentation scene in the part has its own light."),
];
