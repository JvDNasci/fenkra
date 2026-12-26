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
    ("Conferir e montar", "Check and assemble"),
    ("Clique na face da ponta do membro · Esc cancela", "Click the end face of the member · Esc cancels"),
    ("Primeira ponta escolhida · Clique na face do segundo membro", "First end picked · Click the face of the second member"),
    ("Pontas escolhidas · Enter conclui", "Ends picked · Enter finishes"),
    ("Placa de extremidade: clique primeiro na face da ponta do membro", "End plate: first click the end face of the member"),
    ("Chapa de reforço: clique primeiro na aresta de encontro dos dois membros", "Gusset: first click the edge where the two members meet"),
    ("O cordão pede dois conjuntos: comece pelo 1, com as faces do perfil.", "The bead needs two sets: start with set 1, the profile faces."),
    ("Falta o conjunto 2: marque-o e clique na face onde o perfil encosta.", "Set 2 is missing: select it and click the face the profile touches."),
    ("Caixa: arraste no plano destacado para dar largura e comprimento; a altura é o menor lado. Esc desiste.", "Box: drag on the highlighted plane to set width and length; the height is the shorter side. Esc cancels."),
    ("Plano: arraste um retângulo no plano destacado para criar uma superfície aberta. Esc desiste.", "Plane: drag a rectangle on the highlighted plane to create an open surface. Esc cancels."),
    ("Cilindro com tampas: arraste no plano destacado; o menor lado é o diâmetro e a altura. Esc desiste.", "Capped cylinder: drag on the highlighted plane; the shorter side is both diameter and height. Esc cancels."),
    ("Esfera: arraste no plano destacado; o menor lado é o diâmetro. Esc desiste.", "Sphere: drag on the highlighted plane; the shorter side is the diameter. Esc cancels."),
    ("Anel: arraste no plano destacado; o menor lado é o diâmetro externo. Esc desiste.", "Ring: drag on the highlighted plane; the shorter side is the outer diameter. Esc cancels."),
    ("Círculo ou curva não serve de eixo: escolha uma linha reta.", "A circle or curve cannot be an axis: pick a straight line."),
];
