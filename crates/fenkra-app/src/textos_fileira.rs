// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções da fileira de prendedores (B621). Tabela própria para não disputar `i18n.rs` com outras
//! bancadas.

pub static TEXTOS: &[(&str, &str)] = &[
    ("Fileira", "Row"),
    ("Fileira de prendedores", "Fastener row"),
    ("Fileira de rebites, pinos ou parafusos", "Row of rivets, pins or screws"),
    ("Clique na face de apoio e numa aresta: os prendedores acompanham a borda, com o eixo sempre na normal da face, plana ou curva. Passo ou quantidade, distância da borda e uma ou mais linhas, alinhadas ou alternadas. Fura as peças atravessadas e escolhe o comprimento pela espessura. Trocar o tipo mantém as posições.", "Click the support face and an edge: the fasteners follow the edge, with the axis always normal to the face, flat or curved. Pitch or count, edge distance and one or more lines, aligned or staggered. Drills the parts it crosses and picks the length from the thickness. Changing the type keeps the positions."),
    ("Ponha uma fileira de rebites ao longo de uma borda e troque o tipo: as posições ficam.", "Place a row of rivets along an edge and change the type: the positions stay."),
    ("Furos de uma fileira de prendedores: edite a fileira na árvore.", "Holes of a fastener row: edit the row in the tree."),
    ("Editar fileira", "Edit row"),
    ("Duplo clique abre a fileira de novo.", "Double-click opens the row again."),
    // suporte
    ("Face de apoio", "Support face"),
    ("clique na face", "click the face"),
    ("clique numa aresta", "click an edge"),
    ("A face plana ou curva onde a cabeça encosta. O eixo de cada prendedor é a normal dela naquele ponto.", "The flat or curved face the head sits on. Each fastener's axis is its normal at that point."),
    ("A aresta que a fileira acompanha. Clique em outras que se tocam para seguir em cadeia; clicar de novo tira.", "The edge the row follows. Click others that touch it to follow a chain; click again to remove."),
    ("Usar curva da peça", "Use a curve of the part"),
    ("Uma curva ou sketch da própria peça, projetado na face.", "A curve or sketch of the part itself, projected on the face."),
    ("Limpar guia", "Clear guide"),
    ("Tira todas as arestas da guia para escolher de novo.", "Removes every guide edge so you can pick again."),
    ("Do outro lado da curva", "On the other side of the curve"),
    ("A curva fica no meio da face: escolha de que lado dela a fileira corre.", "The curve lies inside the face: choose which side of it the row runs on."),
    ("Falta a face de apoio: clique nela na vista.", "Support face missing: click it in the view."),
    ("Falta a guia: clique numa aresta da face.", "Guide missing: click an edge of the face."),
    ("salve a montagem antes: as peças dos fixadores são gravadas na pasta dela", "save the assembly first: the fastener parts are written to its folder"),
    ("família desconhecida", "unknown family"),
    ("escolha uma face ou uma aresta de uma peça", "pick a face or an edge of a part"),
    ("componente não encontrado", "component not found"),
    ("este é um prendedor da montagem: escolha uma face ou aresta das chapas", "this is a fastener of the assembly: pick a face or edge of the sheets"),
    ("a face precisa ser de uma peça desta montagem: abra o subconjunto", "the face must belong to a part of this assembly: open the subassembly"),
    ("o campo ativo é a guia: clique numa aresta, ou ative a face de apoio", "the active field is the guide: click an edge, or activate the support face"),
    ("esta face não serve de apoio", "this face cannot be the support"),
    ("aresta sem pontos", "edge without points"),
    ("a guia precisa ser da mesma peça da face de apoio", "the guide must belong to the same part as the support face"),
    ("esta aresta não tem face de apoio", "this edge has no support face"),
    // prendedor
    ("Prendedor", "Fastener"),
    ("prendedor", "fastener"),
    ("prendedores", "fasteners"),
    ("Atravessa:", "Goes through:"),
    ("Trocar o tipo mantém as posições e refaz furo, comprimento e lista de peças.", "Changing the type keeps the positions and rebuilds hole, length and bill of materials."),
    ("Medidas de exemplo: confira com o fabricante antes de usar.", "Example dimensions: check with the manufacturer before use."),
    // no assistente
    ("Guia, passo, linhas e furos.", "Guide, pitch, lines and holes."),
    ("Apagar fileira", "Delete row"),
    ("Tira todos os prendedores dela e os furos.", "Removes all its fasteners and the holes."),
    ("Tira este prendedor e o furo dele.", "Removes this fastener and its hole."),
    ("diâmetro do colar", "collar diameter"),
    ("altura do colar", "collar height"),
    // distribuição
    ("Distribuição", "Layout"),
    ("Por passo", "By pitch"),
    ("Distância fixa entre vizinhos; a quantidade sai do comprimento da guia.", "Fixed distance between neighbours; the count comes from the guide length."),
    ("Por quantidade", "By count"),
    ("Tantos por linha, igualmente espaçados entre as folgas das pontas.", "So many per line, evenly spaced between the end gaps."),
    ("Passo da fileira", "Row pitch"),
    ("Centrar na guia", "Centre on guide"),
    ("Divide a sobra pelas duas pontas. Desligado, a contagem começa na folga do início.", "Splits the remainder between both ends. Off, counting starts at the start gap."),
    ("Prendedores por linha", "Fasteners per line"),
    ("Distância da guia", "Distance from guide"),
    ("Folga no início", "Start gap"),
    ("Folga no fim", "End gap"),
    ("Número de linhas", "Number of lines"),
    ("Distância entre linhas", "Distance between lines"),
    ("Alternar as linhas", "Stagger the lines"),
    ("Desloca meio passo uma linha sim, outra não.", "Shifts every other line by half a pitch."),
    // furos
    ("Furar as peças", "Drill the parts"),
    ("São muitos furos: concluir pode levar minutos. Dá para concluir sem furar e ligar os furos no fim.", "That is a lot of holes: finishing may take minutes. You can finish without drilling and turn the holes on at the end."),
    ("Ao concluir, cada peça atravessada recebe um comando de furo com todos os centros. A cabeça embutida escareia a peça de fora.", "On finish, each crossed part gets one hole feature with every centre. A flush head countersinks the outer part."),
    ("Justo", "Tight"),
    ("Médio", "Medium"),
    ("Folgado", "Free"),
    ("Dentro da faixa de furo que a biblioteca traz para o prendedor.", "Within the hole range the library gives for the fastener."),
    ("Medida própria", "Custom size"),
    ("Digite o diâmetro do furo.", "Type the hole diameter."),
    // um só
    ("Um prendedor só", "A single fastener"),
    ("Clique na marca de um prendedor para pular só ele. O tipo de cada um se troca no assistente.", "Click a fastener's mark to skip only that one. Each one's type is changed in the assistant."),
    ("Clique para escolher só este prendedor.", "Click to pick only this fastener."),
    ("Igual", "Same"),
    ("Segue a regra da fileira.", "Follows the row's rule."),
    ("Tira este prendedor e o furo dele. Atalho: Del.", "Removes this fastener and its hole. Shortcut: Del."),
    ("pulado", "skipped"),
    ("Volta este prendedor à regra da fileira.", "Returns this fastener to the row's rule."),
    // avançado
    ("Nome da fileira na árvore.", "Name of the row in the tree."),
    ("Mínimos que avisam (regra prática)", "Minimums that warn (rule of thumb)"),
    ("Valores de partida usuais em chapa rebitada, tirados de material de ensino. Não são norma: ajuste ao seu projeto. A fileira só avisa, nunca muda.", "Usual starting values for riveted sheet, taken from teaching material. They are not a standard: adjust to your design. The row only warns, it never changes."),
    ("Centro até a borda", "Centre to edge"),
    ("Distância mínima do centro à borda da peça, em diâmetros. De partida: 2 na cabeça saliente e 2,5 na embutida.", "Smallest distance from the centre to the part's edge, in diameters. Starts at 2 for protruding heads and 2.5 for flush ones."),
    ("Passo mínimo", "Smallest pitch"),
    ("Distância mínima entre vizinhos da mesma linha, em diâmetros.", "Smallest distance between neighbours in the same line, in diameters."),
    ("Entre linhas", "Between lines"),
    ("Distância mínima entre prendedores de linhas diferentes, em diâmetros.", "Smallest distance between fasteners of different lines, in diameters."),
    ("O maior espaço vazio entre duas peças que ainda conta como a mesma pega.", "The largest empty space between two parts that still counts as one grip."),
    ("Malha", "Mesh"),
    ("Só muda o desenho na tela: medidas, furos e lista de peças são os mesmos.", "Only changes the display: dimensions, holes and bill of materials stay the same."),
    ("Automática", "Automatic"),
    ("Usa a malha mais leve a partir de 200 componentes.", "Uses the lighter mesh from 200 components on."),
    ("Leve", "Light"),
    ("Sempre a malha mais leve.", "Always the lighter mesh."),
    ("Completa", "Full"),
    ("Sempre a malha completa.", "Always the full mesh."),
    ("Grava os furos nas peças. Atalho: Enter.", "Writes the holes to the parts. Shortcut: Enter."),
];

/// Pedaços das mensagens que o motor monta com números no meio, do mais longo para o mais curto.
const PEDACOS: &[(&str, &str)] = &[
    ("passam do comprimento da guia", "exceed the guide length"),
    ("as folgas das pontas", "the end gaps"),
    ("passo pequeno demais: passaria de", "pitch too small: there would be more than"),
    ("prendedores numa linha", "fasteners in a line"),
    ("a fileira passaria de", "the row would have more than"),
    ("a quantidade precisa ficar entre 1 e", "the count must be between 1 and"),
    ("sem faixa de furo na biblioteca: usa o diâmetro do corpo,", "has no hole range in the library: using the shank diameter,"),
    ("Confira o ajuste", "Check the fit"),
    ("menor que o corpo de", "smaller than the shank of"),
    ("só com interferência", "interference fit only"),
    ("com comprimento curto: a pilha pede", "too short: the stack needs"),
    ("sem lugar na face", "with no room on the face"),
    ("sem material no eixo", "with no material on the axis"),
    ("da borda; a regra prática pede", "from the edge; the rule of thumb asks for"),
    ("da linha vizinha; a regra prática pede", "from the next line; the rule of thumb asks for"),
    ("a regra prática pede", "the rule of thumb asks for"),
    ("atravessa a chapa da cabeça, de", "goes through the head-side sheet of"),
    ("com passo de", "at a pitch of"),
    ("não serve numa fileira: escolha rebite, pino com colar ou parafuso", "does not fit a row: choose a rivet, collar pin or screw"),
    ("não tem o tamanho", "has no size"),
    ("diâmetro do furo inválida", "invalid hole diameter"),
    ("quantidade de linhas inválida", "invalid number of lines"),
    ("distância entre linhas inválida", "invalid distance between lines"),
    ("distância inválida", "invalid distance"),
    ("quantidade inválido", "invalid count"),
    ("passo inválido", "invalid pitch"),
    ("folga inválida", "invalid gap"),
    // assistente de prendedores: diagnóstico de uma pilha
    ("não atravessa a pilha (pega + arruelas + porca", "does not go through the stack (grip + washers + nut"),
    ("não alcança a porca (pega + arruelas + porca", "does not reach the nut (grip + washers + nut"),
    ("sem tamanho compatível na família", "has no matching size in the family"),
    ("não cabe na boca de", "does not fit the mouth of"),
    ("assenta na face", "it sits on the face"),
    ("o item de", "the item of"),
    ("a pega pede", "the grip needs"),
    ("vai só até", "only goes up to"),
    ("mm, mas", "mm, but"),
    ("mm de rosca; o mínimo é", "mm of thread; the minimum is"),
    ("engaja", "engages"),
    ("a pilha segue em", "the stack stays at"),
    ("o furo pede", "the hole asks for"),
    ("arruela e porca seguem em", "washer and nut stay at"),
    ("furo Ø", "hole Ø"),
    ("prendedores", "fasteners"),
    ("prendedor", "fastener"),
    ("o cone de", "the cone of"),
    ("Furo de", "Hole of"),
    (" a ", " at "),
];

/// Mensagens inteiras do motor.
pub static MOTOR: &[(&str, &str)] = &[
    ("a guia não tem comprimento", "the guide has no length"),
    ("as arestas da guia não se tocam: escolha uma sequência só", "the guide edges do not touch: pick a single sequence"),
    ("o passo precisa ser maior que zero", "the pitch must be above zero"),
    ("a distância sobre a face não convergiu", "the distance over the face did not converge"),
    ("escolha a guia: uma aresta da face ou uma curva da peça", "pick the guide: an edge of the face or a curve of the part"),
    ("a aresta da guia sumiu da peça: escolha outra", "the guide edge is gone from the part: pick another"),
    ("a curva da guia sumiu da peça: escolha outra", "the guide curve is gone from the part: pick another"),
    ("a peça da face não tem corpo visível", "the part of the face has no visible body"),
    ("a face de apoio sumiu da peça: escolha outra", "the support face is gone from the part: pick another"),
    ("a distância da guia não pode ser negativa: use o outro lado", "the distance from the guide cannot be negative: use the other side"),
    ("as linhas precisam ficar entre 1 e 50", "the lines must be between 1 and 50"),
    ("a distância entre linhas precisa ser maior que zero", "the distance between lines must be above zero"),
    ("a aresta escolhida não é da face de apoio", "the chosen edge does not belong to the support face"),
    ("a face de apoio é estreita demais junto da guia", "the support face is too narrow next to the guide"),
    ("o diâmetro do furo precisa ser maior que zero", "the hole diameter must be above zero"),
    ("salve a montagem: os prendedores são arquivos na pasta dela", "save the assembly: the fasteners are files in its folder"),
    ("a peça da face saiu da montagem", "the part of the face left the assembly"),
];

/// O motor escreve número com ponto; em português a tela mostra vírgula. "B18.3" não é número e fica.
fn com_virgula(t: &str) -> String {
    t.split(' ').map(|p| if p.starts_with(|c: char| c.is_ascii_digit()) { p.replacen('.', ",", 1) } else { p.to_string() }).collect::<Vec<_>>().join(" ")
}

/// Aviso do motor no idioma da interface.
pub fn mensagem(t: &str) -> String {
    let inteira = crate::i18n::tr(t);
    if inteira != t {
        return inteira.to_string();
    }
    if !crate::i18n::english() {
        return com_virgula(t);
    }
    PEDACOS.iter().fold(t.to_string(), |s, (pt, en)| s.replace(pt, en))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mensagem_com_numero_sai_em_ingles() {
        let em_ingles = |t: &str| PEDACOS.iter().fold(t.to_string(), |s, (pt, en)| s.replace(pt, en));
        assert_eq!(em_ingles("11 prendedores a 5 mm da borda; a regra prática pede 7.94 mm"), "11 fasteners at 5 mm from the edge; the rule of thumb asks for 7.94 mm");
        assert_eq!(em_ingles("1 prendedor com comprimento curto: a pilha pede L ≥ 9.6 mm"), "1 fastener too short: the stack needs L ≥ 9.6 mm");
        assert_eq!(com_virgula("ASME B18.3 a 7.94 mm da borda"), "ASME B18.3 a 7,94 mm da borda");
    }
}
