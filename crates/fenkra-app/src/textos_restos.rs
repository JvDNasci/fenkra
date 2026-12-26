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
    // B625: furos em série e passagem de reforçador
    ("em série, com o diâmetro seguindo a altura da alma", "in series, with the diameter following the web height"),
    ("Margem até a borda", "Margin to the edge"),
    ("limitar o diâmetro", "limit the diameter"),
    ("Diâmetro máximo", "Maximum diameter"),
    ("Desenhe uma linha ao longo da alma. Cada furo fica no meio da altura; o diâmetro é a altura ali menos duas margens. Na planificada sai o pré-furo, estimado por volume constante.", "Draw a line along the web. Each hole sits at mid height; its diameter is the height there minus two margins. The flat pattern shows the pilot hole, estimated by constant volume."),
    ("passagem de reforçador", "stiffener cutout"),
    ("Largura da passagem", "Cutout width"),
    ("Altura na alma", "Height into the web"),
    ("Alívio dos cantos", "Corner relief"),
    ("Um ponto do esboço para cada reforçador, perto da borda da alma. O rebaixo atravessa a dobra e a aba e vale na dobrada e na planificada.", "One sketch point per stiffener, near the web edge. The cutout goes through the bend and the flange, folded and flat."),
];
