// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções do escoamento (B603), à parte de `i18n.rs`.

pub static TEXTOS: &[(&str, &str)] = &[
    // ---- barra
    ("Escoamento", "Flow"),
    ("Fluido em volta ou por dentro da peça", "Fluid around or inside the part"),
    ("Abra o painel e siga os passos de 1 a 5: fluido, entrada e saída, grade, calcular e resultado. Vale para fluido lento ou viscoso.", "Open the panel and follow steps 1 to 5: fluid, inlet and outlet, grid, solve and result. Valid for slow or viscous fluid."),
    ("Calcular escoamento", "Solve flow"),
    ("Calcular o caminho do fluido", "Solve the path of the fluid"),
    ("Confira se o Reynolds está na faixa. Calcule e continue trabalhando. Leia a força ou a queda de pressão no painel.", "Check that the Reynolds number is in range. Solve and keep working. Read the force or the pressure drop in the panel."),
    ("Linhas de corrente", "Streamlines"),
    ("Mostrar ou esconder o fluido no 3D", "Show or hide the fluid in 3D"),
    ("Siga as gotas pelas linhas. Troque a cor entre velocidade e pressão. Ligue o plano de corte para ver uma fatia.", "Follow the drops along the lines. Switch the color between speed and pressure. Turn on the section plane to see a slice."),
    // ---- começo
    ("Veja por onde o fluido passa e quanto ele empurra a peça.", "See where the fluid goes and how hard it pushes the part."),
    ("Escolha o fluido.", "Choose the fluid."),
    ("Diga se ele passa em volta ou por dentro, e a velocidade.", "Say whether it goes around or inside, and the speed."),
    ("Escolha a grade.", "Choose the grid."),
    ("Leia a força ou a queda de pressão e siga as linhas no 3D.", "Read the force or the pressure drop and follow the lines in 3D."),
    ("Começar", "Start"),
    ("Cria o estudo com água passando devagar em volta da peça.", "Creates the study with water moving slowly around the part."),
    ("Abre um bocal com garganta e óleo passando por dentro, pronto para calcular.", "Opens a nozzle with a throat and oil flowing inside, ready to solve."),
    ("Bocal com garganta", "Nozzle with throat"),
    ("Passagem que aperta no meio, para ver óleo escoando por dentro", "Passage that narrows in the middle, to watch oil flowing inside"),
    // ---- passo 1
    ("Fluido", "Fluid"),
    ("Água", "Water"),
    ("Ar", "Air"),
    ("Óleo SAE 30", "SAE 30 oil"),
    ("Glicerina", "Glycerin"),
    ("Densidade", "Density"),
    ("Viscosidade", "Viscosity"),
    ("Valores a 20 °C. A viscosidade do óleo e da glicerina muda muito com a temperatura.", "Values at 20 °C. The viscosity of oil and glycerin changes a lot with temperature."),
    ("Massa de um metro cúbico. Exemplo: água 998, ar 1,2.", "Mass of one cubic meter. Example: water 998, air 1.2."),
    ("Quanto o fluido resiste a escorrer. Exemplo: água 1, óleo de motor perto de 290, mel perto de 10000.", "How much the fluid resists flowing. Example: water 1, motor oil about 290, honey about 10000."),
    // ---- passo 2
    ("Entrada e saída", "Inlet and outlet"),
    ("Em volta da peça", "Around the part"),
    ("Por dentro da peça", "Inside the part"),
    ("A peça fica parada num túnel e o fluido passa por ela. Dá a força de arrasto.", "The part stands still in a tunnel and the fluid goes past it. Gives the drag force."),
    ("A peça é o duto: o fluido entra por uma abertura e sai por outra. Dá a queda de pressão.", "The part is the duct: the fluid enters one opening and leaves through another. Gives the pressure drop."),
    ("Direção", "Direction"),
    ("O fluido corre ao longo deste eixo da peça.", "The fluid runs along this axis of the part."),
    ("Entra", "In"),
    ("Sai", "Out"),
    ("entra", "in"),
    ("sai", "out"),
    ("tampada", "plugged"),
    ("O fluido entra por aqui, com a velocidade média escolhida.", "The fluid enters here, at the chosen mean speed."),
    ("O fluido sai por aqui. Pode haver mais de uma saída.", "The fluid leaves here. There can be more than one outlet."),
    ("Achei só uma abertura: o fluido precisa entrar por uma e sair por outra.", "Only one opening found: the fluid needs one to enter and another to leave."),
    ("As aberturas escolhidas não existem mais nesta peça.", "The chosen openings no longer exist in this part."),
    ("Escolher de novo", "Choose again"),
    ("Volta às maiores aberturas da peça.", "Goes back to the largest openings of the part."),
    ("Em volta: a do fluido longe da peça. Por dentro: a média na entrada. Exemplo: 1 m/s é o passo de uma pessoa.", "Around: the fluid speed far from the part. Inside: the mean at the inlet. Example: 1 m/s is walking pace."),
    ("Reynolds", "Reynolds"),
    ("medida", "size"),
    ("Compara a pressa do fluido com a viscosidade. Baixo: as camadas deslizam em ordem. Alto: aparecem redemoinhos e turbulência, que esta conta não enxerga.", "Compares the rush of the fluid with its viscosity. Low: the layers slide in order. High: eddies and turbulence appear, which this analysis cannot see."),
    ("Não vale para este caso: a conta só foi conferida até Reynolds", "Not valid for this case: the analysis was only checked up to Reynolds"),
    ("Com este fluido e esta peça, use até", "With this fluid and part, use up to"),
    ("Só o desenho", "Picture only"),
    ("Calcula no maior Reynolds conferido, só para ver por onde o fluido passa. Não mostra força nem pressão, porque não seriam as do seu caso.", "Solves at the highest checked Reynolds number, only to see where the fluid goes. Shows no force or pressure, because they would not be those of your case."),
    // ---- passo 3
    ("Grossa", "Coarse"),
    ("Intermediária", "Medium"),
    ("O espaço do fluido é cortado em cubos iguais. Grossa responde logo; fina demora mais e erra menos. Compare duas para ver se a resposta parou de mudar.", "The fluid space is cut into equal cubes. Coarse answers fast; fine takes longer and errs less. Compare two to see if the answer stopped changing."),
    ("Montando a grade…", "Building the grid…"),
    ("cubos de", "cubes of"),
    ("até", "up to"),
    ("mil cubos", "thousand cubes"),
    // ---- passo 4
    ("Faz o fluido andar até o caminho parar de mudar, por no máximo 10 minutos. Você pode continuar trabalhando.", "Moves the fluid until its path stops changing, for at most 10 minutes. You can keep working."),
    ("A peça precisa de um corpo sólido; se houver mais de um, escolha qual analisar.", "The part needs a solid body; if there is more than one, choose which to analyze."),
    // ---- passo 5
    ("Desatualizado: a peça, o fluido ou a velocidade mudaram. Os números abaixo são do caso anterior; calcule de novo.", "Out of date: the part, the fluid or the speed changed. The numbers below are from the previous case; solve again."),
    ("Só o desenho, feito com Reynolds", "Picture only, made with Reynolds"),
    ("No seu caso o fluido é mais agitado; força e pressão não aparecem porque não seriam as dele.", "In your case the fluid is more agitated; force and pressure are hidden because they would not be its own."),
    ("O escoamento não parou de mudar no tempo dado. Pode ser que ele oscile de verdade: os números abaixo não servem como resposta.", "The flow did not stop changing in the time given. It may really oscillate: the numbers below are not an answer."),
    ("Só", "Only"),
    ("cubos na passagem mais estreita: use uma grade mais fina antes de confiar nos números.", "cubes across the narrowest passage: use a finer grid before trusting the numbers."),
    ("Reynolds abaixo de 1: as paredes do túnel seguram o fluido e a força sai maior que a real. Os números abaixo não servem como resposta.", "Reynolds below 1: the tunnel walls hold the fluid back and the force comes out higher than the real one. The numbers below are not an answer."),
    ("Há fluido voltando pela saída. Alongue o duto depois da curva ou do degrau; os números abaixo não servem como resposta.", "Fluid is coming back through the outlet. Lengthen the duct after the bend or step; the numbers below are not an answer."),
    ("Força na peça", "Force on the part"),
    ("Empurrão total do fluido na peça parada.", "Total push of the fluid on the still part."),
    ("Coeficiente de arrasto", "Drag coefficient"),
    ("Compara formas: quanto menor, mais fácil o fluido passa. Usa a área de frente da peça.", "Compares shapes: the smaller, the easier the fluid goes by. Uses the frontal area of the part."),
    ("Túnel tapado", "Tunnel blocked"),
    ("Quanto da passagem a peça tapa. As paredes do túnel aumentam um pouco a força em relação ao espaço livre.", "How much of the passage the part blocks. The tunnel walls raise the force a little compared with free space."),
    ("Queda de pressão", "Pressure drop"),
    ("Pressão média na entrada menos a da saída: é o que a bomba precisa vencer nesta peça.", "Mean pressure at the inlet minus the outlet: what the pump has to overcome in this part."),
    ("Vazão", "Flow rate"),
    ("Volume que passa por minuto.", "Volume passing per minute."),
    ("Maior velocidade", "Highest speed"),
    ("No ponto mais rápido do fluido.", "At the fastest point of the fluid."),
    ("Entra menos sai", "In minus out"),
    ("Todo o fluido que entra tem de sair. Perto de zero, a conta fechou.", "All the fluid that enters has to leave. Near zero, the balance closed."),
    ("A força sai um pouco alta, por causa das paredes do túnel. Na esfera de conferência passou da real em 5 a 9 % com Reynolds de 20 a 100, e em 14 % com Reynolds 1.", "The force comes out a little high because of the tunnel walls. On the check sphere it exceeded the real one by 5 to 9 % at Reynolds 20 to 100, and by 14 % at Reynolds 1."),
    ("Desenha as linhas de corrente: o caminho de cada gota.", "Draws the streamlines: the path of each drop."),
    ("Gotas andam pelas linhas, mais rápidas onde o fluido corre mais.", "Drops move along the lines, faster where the fluid runs faster."),
    ("Plano de corte", "Section plane"),
    ("Pinta uma fatia do fluido.", "Paints a slice of the fluid."),
    ("Posição do corte", "Section position"),
    ("Cor pela rapidez do fluido em cada ponto.", "Color by the speed of the fluid at each point."),
    ("Cor pela pressão em relação à saída.", "Color by the pressure relative to the outlet."),
    ("menor", "lowest"),
    ("maior", "highest"),
    ("passos", "steps"),
    ("Conta didática, para comparar opções. Não substitui a análise e a responsabilidade de um engenheiro.", "Teaching analysis, to compare options. It does not replace the analysis and responsibility of an engineer."),
    ("Vale para fluido lento ou viscoso, que não se comprime, em regime parado no tempo. Não vê turbulência, calor, gás em alta velocidade, superfície livre nem peça em movimento. Ar em velocidade de carro ou de ventilador fica fora da faixa.", "Valid for slow or viscous fluid that does not compress, steady in time. It does not see turbulence, heat, high speed gas, free surface or moving parts. Air at car or fan speed is out of range."),
    // ---- erros
    ("O escoamento usa uma peça: abra uma peça primeiro.", "Flow uses a part: open a part first."),
    ("Ainda não há resultado: use Calcular escoamento.", "There is no result yet: use Solve flow."),
    ("A superfície do corpo não está fechada: confira a peça em Reparo antes de calcular.", "The body surface is not closed: check the part in Repair before solving."),
    ("Grade grande demais para a memória. Use um nível mais grosso; peça muito comprida e fina pode não caber.", "Grid too large for the memory. Use a coarser level; a very long and thin part may not fit."),
    ("Não achei abertura. Por dentro, a peça precisa de um furo que saia num dos lados retos dela.", "No opening found. For inside flow, the part needs a hole that comes out on one of its straight sides."),
    ("A entrada não chega à saída. Escolha outra abertura.", "The inlet does not reach the outlet. Choose another opening."),
    ("O fluido escapa para fora da peça. A parede é fina demais para esta grade, ou há uma abertura fora dos lados retos.", "The fluid leaks out of the part. The wall is too thin for this grid, or there is an opening away from the straight sides."),
    ("Reynolds acima da faixa conferida. Diminua a velocidade ou ligue Só o desenho.", "Reynolds above the checked range. Lower the speed or turn on Picture only."),
    ("Faltam dados: confira o fluido, a velocidade e as aberturas.", "Missing data: check the fluid, the speed and the openings."),
    ("A conta ficou instável. Use uma grade mais fina ou menos velocidade.", "The solution became unstable. Use a finer grid or less speed."),
    // ---- curso
    ("Ver o fluido passar", "Watch the fluid go by"),
    ("Na garganta o fluido corre mais e a pressão cai: é isso que as cores mostram.", "In the throat the fluid runs faster and the pressure drops: that is what the colors show."),
    ("Abra o Escoamento, comece o estudo e escolha Óleo SAE 30, Por dentro da peça e 1 m/s.", "Open Flow, start the study and choose SAE 30 oil, Inside the part and 1 m/s."),
    ("Confira o Reynolds, perto de 49, e calcule.", "Check the Reynolds number, about 49, and solve."),
    ("Troque a cor para pressão e veja onde ela cai. Use este botão para esconder as linhas.", "Switch the color to pressure and see where it drops. Use this button to hide the lines."),
    ("Ver por onde o fluido passa e quanto ele empurra ou perde de pressão.", "See where the fluid goes and how much it pushes or loses pressure."),
];

#[cfg(test)]
mod testes {
    use super::TEXTOS;

    #[test]
    fn sem_repetir_dentro_da_tabela() {
        let mut v: Vec<&str> = TEXTOS.iter().map(|t| t.0).collect();
        let n = v.len();
        v.sort_unstable();
        v.dedup();
        assert_eq!(v.len(), n);
    }

    /// Todo texto fixo do painel tem inglês, inclusive os que passam por `passo`, `l` e as listas.
    #[test]
    fn textos_do_painel_tem_traducao() {
        let f = include_str!("escoamento_ui.rs").split("#[cfg(test)]").next().unwrap();
        let mut faltam = vec![];
        for abre in ["tr(\"", "l(\"", "passo(ui, 1, \"", "passo(ui, 2, \"", "passo(ui, 3, \"", "passo(ui, 4, \"", "passo(ui, 5, \"", "\"), \"", "::Grosso, \"", "::Medio, \"", "::Fino, \""] {
            for t in f.split(abre).skip(1).filter_map(|x| x.split('"').next()) {
                if !t.contains('{') && t.chars().any(char::is_alphabetic) && !["N", "Pa", "m/s"].contains(&t) && !crate::i18n::tem_traducao(t) {
                    faltam.push(t.to_string());
                }
            }
        }
        for (nome, _) in fenkra_escoamento::FLUIDOS {
            assert!(crate::i18n::tem_traducao(nome), "{nome}");
        }
        assert!(faltam.is_empty(), "sem tradução: {faltam:#?}");
    }
}
