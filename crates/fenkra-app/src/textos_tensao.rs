// SPDX-License-Identifier: LGPL-2.1-or-later
//! Textos em inglês da tensão na peça do mecanismo (B675).

pub static TEXTOS: &[(&str, &str)] = &[
    ("a peça saiu da montagem", "the part is no longer in the assembly"),
    ("Tensão na peça", "Stress in the part"),
    ("Nenhuma peça móvel tem junta: a conta precisa de uma para servir de apoio.", "No moving part has a joint: the calculation needs one to act as support."),
    ("Calcular tensão", "Calculate stress"),
    ("Leva as forças do movimento para a peça e acha onde ela mais sofre: no pior instante, em cada batida e no fim de curso.", "Takes the forces of the motion to the part and finds where it suffers most: at the worst instant, at each impact and at the end of travel."),
    ("O pico está no apoio e cresce com a malha: olhe também a tensão longe dele, na dica da linha.", "The peak is at the support and grows with the mesh: also check the stress away from it, in the row tooltip."),
    ("Uma força entrou pela face mais próxima do ponto: confira se é a face certa.", "One force entered through the face closest to the point: check that it is the right face."),
    ("O elemento é maior que a parede mais fina: o valor serve para comparar.", "The element is larger than the thinnest wall: use the value only to compare."),
    ("Pré-dimensionamento: nas batidas as outras peças contam como rígidas. Quem aprova é o engenheiro.", "Preliminary sizing: in impacts the other parts count as rigid. The engineer gives the approval."),
    ("Passa do escoamento", "Exceeds yield"),
    ("Aguenta com pouca folga", "Holds with little margin"),
    ("Material sem limite de escoamento", "Material without yield strength"),
    ("Pior instante", "Worst instant"),
    ("Batida em", "Impact on"),
    ("Fim de curso de", "End of travel of"),
    ("Junta de apoio", "Support joint"),
    ("Diferença entre a reação do movimento e a da análise", "Difference between the motion and the analysis reactions"),
    ("Energia da batida", "Impact energy"),
    ("Clique para ver esse instante no 3D.", "Click to see this instant in 3D."),
    ("A conta pode levar um minuto. Você pode continuar trabalhando.", "The calculation can take a minute. You can keep working."),
];
