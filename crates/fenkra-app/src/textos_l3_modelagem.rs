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
    // curva combinada e pontos por arquivo
    ("Combinada", "Combined"),
    ("Curva combinada de dois esboços", "Curve combined from two sketches"),
    ("A curva 3D que tem a forma de um esboço vista de um lado e a do outro vista do outro: muda junto com eles.", "The 3D curve with the shape of one sketch seen from one side and of the other seen from the other: it changes with them."),
    ("Uma curva de cada esboço, em planos diferentes.", "One curve from each sketch, on different planes."),
    ("Pontos de arquivo…", "Points from file…"),
    ("Troca os pontos da curva pelos de um arquivo de texto ou CSV com colunas x, y e z. Aceita vírgula ou ponto decimal.", "Replaces the curve points with those of a text or CSV file with x, y and z columns. Accepts a decimal comma or point."),
    ("Tabela de pontos", "Point table"),
    ("pontos carregados", "points loaded"),
    ("não consegui ler o arquivo", "could not read the file"),
    ("a linha não tem números em x, y e z", "the line has no numbers in x, y and z"),
    ("o arquivo precisa de pelo menos 2 pontos diferentes", "the file needs at least 2 different points"),
    ("o arquivo tem pontos demais (use até 500)", "the file has too many points (use up to 500)"),
    // substituir face
    ("Substituir face", "Replace face"),
    ("Substituir faces por uma superfície (edição direta)", "Replace faces with a surface (direct edit)"),
    ("Troca faces planas por outra face, superfície ou plano: o corpo cresce ou recua até lá.", "Replaces flat faces with another face, surface or plane: the body grows or shrinks up to it."),
    ("Escolha faces de um mesmo plano e a superfície, a face ou o plano que toma o lugar delas: o corpo cresce ou recua até lá. A distância afasta a face do destino; negativa aproxima.", "Pick faces of one plane and the surface, face or plane that takes their place: the body grows or shrinks up to it. The distance moves the face away from the target; negative brings it closer."),
    ("Trocar por", "Replace with"),
    // parâmetro medido
    ("Criar parâmetro que segue a medida", "Create parameter that follows the measurement"),
    ("O parâmetro acompanha a medida: quando a peça muda, ele muda junto. Use em comandos que vêm depois do elemento medido.", "The parameter follows the measurement: when the part changes, it changes too. Use it in commands that come after the measured element."),
    ("Esta medida não tem leitura exata para seguir. Meça raio, área, ângulo, aresta reta ou a distância entre planos ou eixos.", "This measurement has no exact reading to follow. Measure a radius, area, angle, straight edge or the distance between planes or axes."),
    ("Valor lido de uma medida mantida: acompanha a peça.", "Value read from a kept measurement: it follows the part."),
    ("Solta o parâmetro da medida: ele fica com o valor atual e volta a aceitar digitação.", "Releases the parameter from the measurement: it keeps the current value and can be typed again."),
    ("A medida que {} seguia foi apagada: o valor parou no último. Solte o parâmetro da medida ou crie outro.", "The measurement followed by {} was deleted: the value stopped at the last one. Release the parameter from the measurement or create another."),
    ("{} parou no último valor: o elemento medido não existe mais ou mudou de tipo. Meça de novo ou solte o parâmetro da medida.", "{} stopped at the last value: the measured element no longer exists or changed type. Measure again or release the parameter from the measurement."),
    ("{} parou no último valor: a leitura agora é aproximada. Meça raio, área, ângulo, aresta reta ou a distância entre planos ou eixos.", "{} stopped at the last value: the reading is now approximate. Measure a radius, area, angle, straight edge or the distance between planes or axes."),
    ("Dependência em círculo: {} segue uma medida que depende de {}, e ele usa esse parâmetro. O valor parou no último: tire o parâmetro de lá ou solte-o da medida.", "Circular dependency: {} follows a measurement that depends on {}, which uses this parameter. The value stopped at the last one: remove the parameter from there or release it from the measurement."),
    ("Dependência em círculo: {} segue uma medida da chapa, e os dados da chapa usam esse parâmetro. O valor parou no último.", "Circular dependency: {} follows a sheet metal measurement, and the sheet data uses this parameter. The value stopped at the last one."),
    ("Dependência em círculo: {} muda a própria medida a cada cálculo. O valor parou no último: use o parâmetro num comando que não mexa no elemento medido.", "Circular dependency: {} changes its own measurement on every calculation. The value stopped at the last one: use the parameter in a command that does not touch the measured element."),
];
