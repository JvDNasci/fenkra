// SPDX-License-Identifier: LGPL-2.1-or-later
//! B636: mensagens do motor que o painel do pórtico mostra, no idioma da interface. Como em
//! `textos_fileira`: a frase inteira do dicionário ou, nas que levam nomes e números, os pedaços fixos.

/// Pedaços fixos das mensagens da análise, das soldas e das ligações. Os mais longos são trocados
/// primeiro.
static PEDACOS: &[(&str, &str)] = &[
    // combinações e nomes de linha
    ("permanente + sobrecarga", "dead + live"),
    ("guarda-corpo distribuída ", "guard rail distributed "),
    ("guarda-corpo concentrada ", "guard rail point load "),
    ("para fora", "outward"),
    ("para dentro", "inward"),
    ("no sentido contrário a ", "against direction "),
    ("no sentido ", "in direction "),
    ("degrau com carga concentrada", "tread with point load"),
    ("horizontal na plataforma ", "horizontal on the platform "),
    (" (linha ", " (line "),
    ("ligação por encosto", "contact connection"),
    // modelo de barras
    ("estrutura instável: sem caminho até um apoio: ", "unstable structure: no path to a support: "),
    (". Apoie, ligue ao resto ou deixe fora do modelo", ". Support it, connect it or leave it out of the model"),
    ("estrutura instável: há um mecanismo. O nó ", "unstable structure: there is a mechanism. Node "),
    (" sem resistência (apoios ou ligações insuficientes)", " with no stiffness (not enough supports or connections)"),
    ("não há membros estruturais", "there are no structural members"),
    (" não é reta (curva ainda não entra no pórtico)", " is not straight (curves are not part of the frame yet)"),
    (" ainda não entra na análise de pórtico", " is not part of the frame analysis yet"),
    (" ainda não entra na verificação", " is not checked yet"),
    ("sem apoio: marque ao menos um nó como apoio", "no support: mark at least one node as a support"),
    ("sem apoio: marque os apoios na janela do pórtico", "no support: mark the supports in the frame window"),
    ("sem carga: ponha a carga na janela do pórtico", "no load: add the load in the frame window"),
    // barras
    ("resistência não verificada: ", "strength not checked: "),
    ("seção esbelta demais: ", "section far too slender: "),
    (" passa do que a norma prevê; a barra não pode ser usada comprimida", " is beyond what the standard covers; the member cannot be used in compression"),
    ("seção esbelta: ", "slender section: "),
    (" passa do limite ", " exceeds the limit "),
    ("; flambagem local na compressão com Q = ", "; local buckling in compression with Q = "),
    ("barra chata: flexão no eixo forte sem reserva plástica, com flambagem lateral elástica no comprimento entre nós", "flat bar: strong-axis bending without plastic reserve, with elastic lateral buckling over the length between nodes"),
    ("esbeltez KL/r = ", "slenderness KL/r = "),
    (" passa de 200 (limite da norma para barra comprimida)", " is above 200 (standard limit for compression members)"),
    // soldas
    ("o cordão é uma reta só e não segura o giro em torno dela", "the bead is a single straight line and cannot hold rotation about itself"),
    ("): solde também outro lado", "): weld another side too"),
    (" não entra no pórtico: é curva, foi deixada de fora ou não tem caminho até um apoio", " is not in the frame: it is curved, was left out or has no path to a support"),
    ("no pórtico a linha de ", "in the frame the line of "),
    (" não chega à de ", " does not reach that of "),
    (": leve a linha até o eixo da outra barra e encurte só o tubo", ": extend the line to the other member's axis and shorten only the tube"),
    (" é soldada de lado, mas no nó dela há apoio ou outra barra: a força se divide e não é calculada", " is side welded, but its node has a support or another member: the force splits and is not calculated"),
    (" está solta no pórtico: marque o apoio ou a carga nela", " is loose in the frame: mark a support or load on it"),
    ("a ponta de ", "the end of "),
    ("o que chega na face não é um tubo: sem fórmula aqui", "what reaches the face is not a tube: no formula here"),
    ("chapa ao longo do tubo ou de área na face: sem fórmula aqui", "plate along the tube or with area on the face: no formula here"),
    ("perna de ", "leg of "),
    (" acima da máxima de ", " above the maximum of "),
    (" na borda de uma peça de ", " at the edge of a part of "),
    (" abaixo da mínima de ", " below the minimum of "),
    (" para peça de ", " for a part of "),
    ("folga de ", "gap of "),
    (" entre as peças: a conta usa a perna menos a folga", " between the parts: the calculation uses the leg minus the gap"),
    ("há trecho com menos de ", "there is a segment shorter than "),
    (", o comprimento mínimo de um filete que trabalha", ", the minimum length of a working fillet"),
    ("um lado do cordão cai fora das peças em ", "one side of the bead falls outside the parts at "),
    (": a chapa ou a cantoneira passa da borda da outra peça, as faces são rentes ou a folga é grande", ": the plate or angle overhangs the other part, the faces are flush or the gap is large"),
    ("ângulo de ", "angle of "),
    (" entre as peças, abaixo dos 60° do filete comum: a garganta em ângulo agudo pede a redução da raiz da norma de soldagem, que o programa não tem", " between the parts, below the 60° of a common fillet: an acute throat needs the root reduction of the welding code, which the program does not have"),
    (" entre as peças, acima dos 135° em que o cordão ainda é filete", " between the parts, above the 135° up to which the bead is still a fillet"),
    (" é mais fina que a perna: contando só a espessura dela o aproveitamento é ", " is thinner than the leg: counting only its thickness the utilisation is "),
    ("a peça de ", "the part of "),
    ("parede do tubo NÃO VERIFICADA: ", "tube wall NOT CHECKED: "),
    ("sem caminho de carga claro até uma ponta de barra", "no clear load path to a member end"),
    ("sem cordão: ", "no bead: "),
    (" no centro do grupo (", " at the group centre ("),
    (" de cordão); pior ponto ", " of bead); worst point "),
    ("; aproveitamento ", "; utilisation "),
    ("filete de ", "fillet of "),
    ("metal da solda ", "weld metal "),
    ("metal base ", "base metal "),
    // parede do tubo
    ("parede esbelta", "slender wall"),
    ("limite ", "limit "),
    ("tubo redondo em face plana: sem fórmula aqui", "round tube on a flat face: no formula here"),
    ("ângulo entre os tubos abaixo de 30°", "angle between tubes below 30°"),
    ("proporção do tubo que chega", "proportion of the incoming tube"),
    (" fora de ", " outside "),
    ("abaixo de ", "below "),
    ("acima de ", "above "),
    ("o tubo que chega é mais largo que a face", "the incoming tube is wider than the face"),
    ("parede do tubo que chega esbelta", "slender wall on the incoming tube"),
    ("o tubo que recebe está tensionado demais para a fórmula", "the receiving tube is too highly stressed for the formula"),
    (": falta a parede lateral do tubo que recebe (e os momentos)", ": the side wall of the receiving tube (and the moments) is missing"),
    ("chapa com ", "plate with "),
    ("momento na chapa soldada na face não verificado", "moment on the plate welded to the face not checked"),
    ("só tubo redondo soldado em tubo redondo tem fórmula aqui", "only a round tube welded to a round tube has a formula here"),
    // ligações
    ("a barra da ligação não entra no pórtico ou não tem caminho até um apoio", "the connection member is not in the frame or has no path to a support"),
    ("não há apoio do pórtico nesta base", "there is no frame support at this base"),
    ("o pórtico não dá esforço nesta ponta: confira as cargas", "the frame gives no force at this end: check the loads"),
    ("momento nos dois planos somado num só (seção e placa quadradas): a favor da segurança", "moments in both planes added into one (square section and plate): on the safe side"),
    ("torção de ", "torsion of "),
    (" na ponta: não é calculada nos parafusos", " at the end: not calculated in the bolts"),
    ("no plano de menor inércia: a ligação é calculada num plano só", "in the weak plane: the connection is calculated in one plane only"),
    ("momento de ", "moment of "),
    ("a conta da cantoneira usa só o cortante: a normal e o momento da ponta não foram verificados", "the angle calculation uses shear only: end axial force and moment were not checked"),
    ("efeito de alavanca nos parafusos tracionados e flexão das chapas não calculados", "prying on bolts in tension and plate bending not calculated"),
    ("arrancamento do concreto, ancoragem e aderência do chumbador não calculados (dependem do produto e da fundação); concreto suposto C25 e aço da chapa e do chumbador 250/400 MPa", "concrete breakout, anchorage and anchor bond not calculated (they depend on the product and the foundation); concrete assumed C25, plate and anchor steel 250/400 MPa"),
    ("o plano da ligação não tem conta para este esforço", "the connection design has no calculation for this force"),
    ("o pré-dimensionamento passou do limite", "the preliminary sizing is over the limit"),
    ("a arruela do chumbador entra na seção do pilar: aumente a placa", "the anchor washer overlaps the column section: enlarge the plate"),
    ("a flexão da chapa de base sob arranque não foi verificada", "base plate bending under uplift was not checked"),
    ("distância do furo à borda de ", "hole to edge distance of "),
    ("distância entre furos de ", "hole spacing of "),
    // aviso das cargas
    ("`travessao_superior` deu a carga do guarda-corpo também a quem não parece travessão: ", "the top rail also gave the guard rail load to members that do not look like rails: "),
    (". O nome casa pelo começo: escreva o nome inteiro do travessão", ". Check the chosen members"),
];

/// Mensagem do motor no idioma da interface.
pub fn mensagem(t: &str) -> String {
    let inteira = crate::i18n::tr(t);
    if inteira != t || !crate::i18n::english() {
        return inteira.to_string();
    }
    em_pedacos(t)
}

fn em_pedacos(t: &str) -> String {
    static ORDEM: std::sync::OnceLock<Vec<(&str, &str)>> = std::sync::OnceLock::new();
    let ordem = ORDEM.get_or_init(|| {
        let mut v = PEDACOS.to_vec();
        v.sort_by_key(|p| std::cmp::Reverse(p.0.len()));
        v
    });
    ordem.iter().fold(t.to_string(), |s, (pt, en)| s.replace(pt, en))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combinacoes_e_avisos_saem_em_ingles() {
        assert_eq!(em_pedacos("permanente + sobrecarga"), "dead + live");
        assert_eq!(em_pedacos("guarda-corpo distribuída para fora: Trilho (linha 1)"), "guard rail distributed outward: Trilho (line 1)");
        assert_eq!(em_pedacos("esbeltez KL/r = 230 passa de 200 (limite da norma para barra comprimida)"), "slenderness KL/r = 230 is above 200 (standard limit for compression members)");
        assert_eq!(em_pedacos("perna de 2.0 mm abaixo da mínima de 3 mm para peça de 4.00 mm"), "leg of 2.0 mm below the minimum of 3 mm for a part of 4.00 mm");
    }
}
