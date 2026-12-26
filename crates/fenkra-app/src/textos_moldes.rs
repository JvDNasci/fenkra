// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções da análise de moldagem e do comando Molde (B129) e do envelope de movimento (B122).
//! Tabela própria para não disputar `i18n.rs` com outras bancadas.

pub static TEXTOS: &[(&str, &str)] = &[
    // B129: análise
    ("Digitada", "Typed"),
    ("Escreva a direção em X, Y e Z; não precisa ter comprimento 1.", "Type the direction in X, Y and Z; its length does not have to be 1."),
    ("Direção em que o molde abre.", "Direction in which the mold opens."),
    ("A direção é zero: digite um valor em X, Y ou Z.", "The direction is zero: type a value in X, Y or Z."),
    ("Corpo que a análise por face e a linha de partição medem.", "Body measured by the per-face analysis and the parting line."),
    ("Não há corpo para analisar.", "There is no body to analyze."),
    ("Contra-saídas (clique para ver a face)", "Undercuts (click to see the face)"),
    ("Área da face que bate em outra parte da peça quando o molde abre.", "Area of the face that hits another part of the piece when the mold opens."),
    ("Linha de partição", "Parting line"),
    ("Contorno onde a peça deixa de olhar para a abertura e passa a olhar para o outro lado, com a superfície que divide o molde em volta dele.", "Outline where the part stops facing the opening and starts facing the other side, with the surface that splits the mold around it."),
    ("Plana, na altura", "Planar, at height"),
    ("Não é plana, alturas de", "Not planar, heights of"),
    ("Não achei um contorno fechado nesta direção.", "No closed outline found in this direction."),
    // B129: comando Molde
    ("Macho", "Core"),
    ("Separar a peça em cavidade e macho", "Split the part into cavity and core"),
    ("Põe um bloco em volta do corpo ativo, corta na linha de partição e cria duas metades: cavidade e macho. A peça cresce pela contração digitada e a soma dos volumes é conferida. A peça original não muda.", "Puts a block around the active body, cuts it at the parting line and creates two halves: cavity and core. The part grows by the typed shrinkage and the sum of the volumes is checked. The original part does not change."),
    ("Peça a moldar", "Part to mold"),
    ("Abertura", "Opening"),
    ("Direção X", "Direction X"),
    ("Direção Y", "Direction Y"),
    ("Direção Z", "Direction Z"),
    ("A cavidade fica do lado para onde a direção aponta. O mapa de inclinação mostra as contra-saídas de cada direção.", "The cavity is on the side the direction points to. The draft map shows the undercuts of each direction."),
    ("digitar a altura da partição", "type the parting height"),
    ("Altura da partição", "Parting height"),
    ("Medida da origem da peça, ao longo da direção.", "Measured from the part origin, along the direction."),
    ("A altura sai da silhueta da peça. Quando o contorno não é plano, o comando pede a altura.", "The height comes from the part silhouette. When the outline is not planar, the command asks for the height."),
    ("Contração do material", "Material shrinkage"),
    ("Quanto o plástico encolhe ao esfriar. Use o valor da ficha do material: ele muda com o tipo e o reforço.", "How much the plastic shrinks as it cools. Use the value from the material data sheet: it changes with grade and reinforcement."),
    ("Margem em volta", "Margin around"),
    ("Bloco da cavidade", "Cavity block"),
    ("Bloco do macho", "Core block"),
    ("Afastar as metades", "Separate the halves"),
    ("Só muda a posição, para ver dentro. Deixe em 0 antes de exportar o molde fechado.", "Only changes the position, to see inside. Set it to 0 before exporting the closed mold."),
];
