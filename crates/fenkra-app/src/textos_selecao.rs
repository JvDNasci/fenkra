// SPDX-License-Identifier: LGPL-2.1-or-later
//! B608: estados do campo de seleção (o que ele espera e o que recusa), à parte de `i18n.rs`.

pub static TEXTOS: &[(&str, &str)] = &[
    ("aguardando: clique num esboço ou numa curva", "waiting: click a sketch or a curve"),
    ("aguardando: clique numa linha, aresta reta ou eixo", "waiting: click a line, straight edge or axis"),
    ("aguardando: clique numa face", "waiting: click a face"),
    ("aguardando: clique numa aresta", "waiting: click an edge"),
    ("aguardando: clique num corpo", "waiting: click a body"),
    ("aguardando: clique num plano ou face plana", "waiting: click a plane or flat face"),
    ("aguardando: clique num ponto ou vértice", "waiting: click a point or vertex"),
    ("aguardando: clique numa curva ou aresta", "waiting: click a curve or edge"),
    ("aguardando: clique numa superfície ou face", "waiting: click a surface or face"),
    ("Mostrar opções", "Show options"),
    ("Círculo ou curva não serve de eixo: escolha uma linha reta.", "A circle or curve cannot be an axis: pick a straight line."),
];
