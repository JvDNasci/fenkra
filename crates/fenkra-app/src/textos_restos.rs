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
];
