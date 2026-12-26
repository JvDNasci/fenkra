// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções da leva 3 de modelagem (padrão ao longo de curva, término da revolução, curvas por arquivo e
//! combinada, substituir face, parâmetro medido). Tabela própria para não disputar `i18n.rs`.

pub static TEXTOS: &[(&str, &str)] = &[
    // padrão ao longo de curva
    ("Ao longo de curva", "Along curve"),
    ("Padrão ao longo de curva", "Pattern along curve"),
    ("Repete ao longo de uma curva ou aresta, por quantidade e espaçamento; as cópias podem girar com ela.", "Repeats along a curve or edge, by count and spacing; the copies can turn with it."),
    ("Acompanha uma curva ou aresta", "Follows a curve or edge"),
    ("a cada distância", "at each distance"),
    ("por igual na curva inteira", "evenly over the whole curve"),
    ("girar com a curva", "turn with the curve"),
    ("O original fica onde está e vale como preso ao começo da curva: cada cópia anda dele o que a curva anda.", "The original stays where it is and counts as attached to the start of the curve: each copy moves from it as far as the curve does."),
    // término da revolução e da ranhura
    ("Gira o ângulo digitado", "Turns by the typed angle"),
    ("Para na primeira parede do corpo nesse sentido", "Stops at the first wall of the body in that direction"),
    ("Termina numa superfície ou face", "Ends at a surface or face"),
    ("Até o vértice", "Up to vertex"),
    ("Para no meio plano que passa pelo eixo e pelo ponto", "Stops at the half plane through the axis and the point"),
];
