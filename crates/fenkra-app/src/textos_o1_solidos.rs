// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções dos textos de B493 (regiões), B495 (furo em etapas), B494 (filete) e B616 (texto gravado).

pub static TEXTOS: &[(&str, &str)] = &[
    // B493
    ("Regiões", "Regions"),
    ("Região", "Region"),
    ("Cada região é um pedaço fechado do sketch. Passe o mouse para ver qual é; marque as que viram sólido. Também vale clicar nela no 3D. Exemplo: marque só a parte comum de um círculo com um retângulo.", "Each region is a closed piece of the sketch. Hover to see which one it is; check the ones that become solid. You can also click it in 3D. Example: check only the common part of a circle and a rectangle."),
    ("Nenhuma marcada: vale o perfil inteiro.", "None checked: the whole profile is used."),
    ("Usar o perfil inteiro", "Use the whole profile"),
    ("uma região escolhida não existe mais no sketch: escolha as regiões de novo", "a chosen region no longer exists in the sketch: choose the regions again"),
    ("escolher regiões pede um sketch com contorno fechado", "choosing regions needs a sketch with a closed contour"),
    // B495
    ("1. Tipo", "1. Type"),
    ("2. Posições", "2. Positions"),
    ("Norma, tipo, tamanho, ajuste e profundidade do furo.", "Standard, type, size, fit and depth of the hole."),
    ("Onde furar: clique na peça ou use os pontos de um sketch. Cada ponto é um furo.", "Where to drill: click on the part or use the points of a sketch. Each point is a hole."),
    ("Cabeça", "Head"),
    ("Allen", "Socket head"),
    ("Sextavada", "Hex head"),
    ("Parafuso de cabeça cilíndrica com sextavado interno: o rebaixo é justo na cabeça. Ex.: M6 tem Ø11.", "Socket head cap screw: the counterbore fits the head closely. E.g. M6 gets Ø11."),
    ("Parafuso de cabeça sextavada: o rebaixo é maior, para caber a chave soquete. Ex.: M6 tem Ø18.", "Hex head bolt: the counterbore is larger, to fit a socket wrench. E.g. M6 gets Ø18."),
    ("Cotas das posições", "Position dimensions"),
    ("Coordenada do centro do furo, em mm. O furo continua sendo levado até a superfície da peça. Exemplo: 25.", "Coordinate of the hole center, in mm. The hole is still carried to the surface of the part. Example: 25."),
    ("Ponto", "Point"),
    // B494
    ("o filete completo pede três faces nesta ordem: a do meio (a que some) e depois as duas laterais paralelas que encostam nela", "full round needs three faces in this order: the middle one (which disappears), then the two parallel side faces touching it"),
];
