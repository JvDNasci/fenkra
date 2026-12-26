// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções da frente dos restos (B562, B487, B488, B561, B625, B150). Tabela própria para não disputar
//! `i18n.rs` com outras bancadas.

pub static TEXTOS: &[(&str, &str)] = &[
    // B562: rótulos dos inversores
    ("Lado do plano", "Side of the plane"),
    ("Sentido do deslocamento", "Offset direction"),
    ("Sentido da hélice", "Helix direction"),
    ("Sentido da linha", "Line direction"),
    ("Sentido do cilindro", "Cylinder direction"),
    ("Ponta de onde se mede", "End to measure from"),
    ("Lado que se move", "Moving side"),
    ("Lado da dobra", "Bend side"),
    ("Lado da rampa", "Ramp side"),
    ("Lado da chapa", "Side of the sheet"),
    ("Parede para fora: mantém o volume interno.", "Wall outward: keeps the inner volume."),
    ("Parede para dentro: mantém a medida de fora.", "Wall inward: keeps the outer size."),
    // B150: alumínio com ranhura T
    ("Perfil com ranhura T", "T-slot profile"),
    ("Alumínio com ranhura T", "T-slot aluminium"),
    ("Alumínio com ranhura T (medidas sugeridas)", "T-slot aluminium (suggested sizes)"),
    ("lábio", "lip"),
    ("largura interna", "inner width"),
    ("furo central", "centre hole"),
    // B561: listas que só tiram
    ("Marque os itens (Ctrl e Shift somam) e use Del ou ✖ para tirar.", "Mark the items (Ctrl and Shift add) and use Del or ✖ to remove them."),
    ("nenhum elemento", "no elements"),
    // B625: passagem de reforçador
    ("passagem de reforçador", "stiffener cutout"),
    ("Largura da passagem", "Cutout width"),
    ("Altura na alma", "Height into the web"),
    ("Alívio dos cantos", "Corner relief"),
    ("Um ponto do esboço para cada reforçador, perto da borda da alma. O rebaixo atravessa a dobra e a aba e vale na dobrada e na planificada.", "One sketch point per stiffener, near the web edge. The cutout goes through the bend and the flange, folded and flat."),
    // ADR 0157: entrada de qualquer origem
    ("Criar aqui", "Create here"),
    ("Cria a linha ou o contorno a partir da peça, sem sair do comando: interseção, projeção ou borda de face. O elemento segue o modelo.", "Creates the line or outline from the part without leaving the command: intersection, projection or face boundary. The element follows the model."),
    ("Plano com face", "Plane with face"),
    ("Plano com corpo", "Plane with body"),
    ("Projetar curva no plano", "Project curve onto plane"),
    ("Contorno da face", "Face outline"),
    ("A linha em que o plano corta a face. Serve de linha de dobra, aba e parede fina.", "The line where the plane cuts the face. Works as a bend line, flange and thin wall."),
    ("O contorno em que o plano corta o corpo inteiro. Clique em qualquer face do corpo.", "The outline where the plane cuts the whole body. Click any face of the body."),
    ("A curva ou aresta levada ao plano, na direção normal a ele.", "The curve or edge taken to the plane, along its normal."),
    ("A borda de uma face plana, com os furos dela.", "The boundary of a planar face, with its holes."),
    ("Escolha no 3D o que falta nos campos acima.", "Pick in the 3D view what is missing in the fields above."),
];
