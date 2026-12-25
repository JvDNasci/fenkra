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
    ("Parafuso de cabeça sextavada: o rebaixo é maior, para caber a chave soquete. O diâmetro é uma sugestão: confira o da sua chave.", "Hex head bolt: the counterbore is larger, to fit a socket wrench. The diameter is a suggestion: check your wrench."),
    ("sugestão: confira o diâmetro da sua chave soquete", "suggestion: check the diameter of your socket wrench"),
    ("O diâmetro do rebaixo não vem de norma: é um valor de partida, que pode ser editado. A profundidade usa a altura da cabeça da ISO 4017.", "The counterbore diameter does not come from a standard: it is an editable starting value. The depth uses the ISO 4017 head height."),
    ("Cotas das posições", "Position dimensions"),
    ("Coordenada do centro do furo, em mm. O furo continua sendo levado até a superfície da peça. Exemplo: 25.", "Coordinate of the hole center, in mm. The hole is still carried to the surface of the part. Example: 25."),
    ("Ponto", "Point"),
    // B494
    ("Manter recursos", "Keep features"),
    ("Quando o filete passa por cima de um furo ou ressalto da face, o recurso continua lá: o filete é feito sem ele e o recurso volta depois. Exemplo: furo a 3 mm da borda com filete de 5 mm.", "When the fillet runs over a hole or boss on the face, the feature stays: the fillet is built without it and the feature comes back afterwards. Example: a hole 3 mm from the edge with a 5 mm fillet."),
    // B616
    ("Texto", "Text"),
    ("Texto no lugar do perfil", "Text instead of the profile"),
    ("Grava o texto na peça (operação Remover) ou faz relevo (Adicionar). O sketch dá o plano: use um sketch na face plana onde o texto vai. A distância é a profundidade ou a altura.", "Engraves the text on the part (Remove) or embosses it (Add). The sketch gives the plane: use a sketch on the flat face that receives the text. The distance is the depth or height."),
    ("Fonte da letra", "Font"),
    ("IBM Plex Sans negrito", "IBM Plex Sans bold"),
    ("Altura da letra", "Letter height"),
    ("Posição U do texto", "Text position U"),
    ("Posição V do texto", "Text position V"),
    ("Giro do texto", "Text rotation"),
    ("Palavra ou frase de uma linha. Exemplo: FENKRA 01.", "A word or phrase on one line. Example: FENKRA 01."),
    ("o filete completo pede três faces nesta ordem: a do meio (a que some) e depois as duas laterais paralelas que encostam nela", "full round needs three faces in this order: the middle one (which disappears), then the two parallel side faces touching it"),
];
