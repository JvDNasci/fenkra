// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções da bancada Simulação (B159), à parte de `i18n.rs`.

pub static TEXTOS: &[(&str, &str)] = &[
    // ---- barra
    ("Simulação", "Simulation"),
    ("Estudo", "Study"),
    ("Cargas", "Loads"),
    ("Resultado", "Result"),
    ("Abrir o estudo da peça", "Open the part study"),
    ("Abra o painel do estudo. Siga os passos de 1 a 6. O estudo fica guardado na peça.", "Open the study panel. Follow steps 1 to 6. The study is stored in the part."),
    ("Fixar", "Fix"),
    ("Prender faces da peça", "Hold faces of the part"),
    ("Clique nas faces que não se movem. Confira o símbolo de apoio no 3D. Exemplo: a face encostada na parede.", "Click the faces that do not move. Check the support symbol in 3D. Example: the face against the wall."),
    ("Força", "Force"),
    ("Empurrar ou puxar uma face", "Push or pull a face"),
    ("Clique na face que recebe a força. Digite o valor em newtons. Escolha a direção e confira a seta no 3D.", "Click the face that takes the force. Type the value in newtons. Choose the direction and check the arrow in 3D."),
    ("Pressão", "Pressure"),
    ("Pressão contra as faces", "Pressure against the faces"),
    ("Clique nas faces que recebem a pressão. Digite o valor em MPa. A pressão empurra sempre de frente para a face.", "Click the faces that take the pressure. Type the value in MPa. Pressure always pushes square to the face."),
    ("Peso da própria peça", "Weight of the part itself"),
    ("Acrescente o peso ao estudo. Confira para que lado fica o chão. A densidade vem do material.", "Add the weight to the study. Check which way is down. The density comes from the material."),
    ("Calcular", "Solve"),
    ("Calcular tensão e deslocamento", "Solve for stress and displacement"),
    ("Confira se não falta nada em vermelho. Calcule e continue trabalhando. Leia o fator de segurança no painel.", "Check that nothing is missing in red. Solve and keep working. Read the safety factor in the panel."),
    ("Mostrar ou esconder o resultado no 3D", "Show or hide the result in 3D"),
    ("Escolha tensão, deslocamento ou segurança. Compare a cor com a legenda. Anime para ver como a peça se mexe.", "Choose stress, displacement or safety. Compare the color with the legend. Animate to see how the part moves."),
    // ---- começo
    ("Veja se a peça aguenta a carga antes de fabricar.", "See if the part holds the load before making it."),
    ("Confira o material da peça.", "Check the part material."),
    ("Fixar: clique nas faces presas.", "Fix: click the held faces."),
    ("Força, pressão ou peso: diga o que empurra.", "Force, pressure or weight: say what pushes."),
    ("Calcular.", "Solve."),
    ("Leia o fator de segurança e refine até parar de mudar.", "Read the safety factor and refine until it stops changing."),
    ("Começar por Fixar", "Start with Fix"),
    ("Abrir o exemplo", "Open the example"),
    ("Abre um suporte de aço com 500 N na ponta, já preso, pronto para calcular.", "Opens a steel bracket with 500 N at the tip, already held, ready to solve."),
    ("Suporte engastado", "Cantilever bracket"),
    ("Braço de aço para prender, carregar e simular", "Steel arm to hold, load and simulate"),
    ("Estimativa para orientar o projeto. Não substitui a análise e a responsabilidade de um engenheiro.", "Estimate to guide the design. It does not replace the analysis and responsibility of an engineer."),
    ("Vale para uma peça só, com deformação pequena e carga parada. Não vê fadiga, flambagem, impacto, contato, solda nem temperatura.", "Valid for a single part with small deformation and a steady load. It does not see fatigue, buckling, impact, contact, welds or temperature."),
    // ---- material
    ("(sem material)", "(no material)"),
    ("É o material da peça ou do corpo; troque em Propriedades.", "It is the material of the part or body; change it in Properties."),
    ("Digitar valores", "Type values"),
    ("Use os números do certificado do fornecedor no lugar dos da tabela. Exemplo: aço com escoamento de 350 MPa.", "Use the numbers from the supplier certificate instead of the table. Example: steel with a yield of 350 MPa."),
    ("Módulo de elasticidade: quanto o material resiste a esticar. Exemplo: aço 205000, alumínio 69000.", "Elastic modulus: how much the material resists stretching. Example: steel 205000, aluminum 69000."),
    ("Coeficiente de Poisson: quanto afina quando estica. Exemplo: 0,3 para a maioria dos metais.", "Poisson ratio: how much it thins when stretched. Example: 0.3 for most metals."),
    ("escoamento", "yield"),
    ("Tensão em que o material começa a ficar torto de vez. Exemplo: aço 1020 laminado, perto de 210.", "Stress at which the material starts to bend for good. Example: rolled 1020 steel, near 210."),
    ("Valor típico para:", "Typical value for:"),
    ("Confira no certificado.", "Check the certificate."),
    ("laminado a quente", "hot rolled"),
    ("recozido", "annealed"),
    ("fundido", "cast"),
    ("têmpera H32", "temper H32"),
    ("têmpera T6", "temper T6"),
    ("depende da liga", "depends on the alloy"),
    ("depende da têmpera", "depends on the temper"),
    ("frágil, sem escoamento", "brittle, no yield"),
    ("elastômero, não é linear", "elastomer, not linear"),
    ("muda com a direção da fibra", "changes with the grain direction"),
    ("típico, peça injetada", "typical, molded part"),
    ("não conferido em duas fontes", "not checked against two sources"),
    // ---- condições
    ("Onde está presa", "Where it is held"),
    ("O que empurra", "What pushes"),
    ("Fixação", "Fixed"),
    ("Peso", "Weight"),
    ("+ Fixar", "+ Fix"),
    ("+ Força", "+ Force"),
    ("+ Pressão", "+ Pressure"),
    ("+ Peso", "+ Weight"),
    ("Acrescenta faces que não se movem.", "Adds faces that do not move."),
    ("Acrescenta uma força em newtons.", "Adds a force in newtons."),
    ("Acrescenta uma pressão contra as faces.", "Adds a pressure against the faces."),
    ("Acrescenta o peso da própria peça.", "Adds the weight of the part itself."),
    ("Abre os campos. Com eles abertos, o clique numa face do 3D entra aqui.", "Opens the fields. While open, a click on a 3D face goes here."),
    ("Tirar do estudo", "Remove from the study"),
    ("1 face", "1 face"),
    ("faces", "faces"),
    ("contra a face", "against the face"),
    ("puxando a face", "pulling the face"),
    ("Contra a face", "Against the face"),
    ("Empurra a face de fora para dentro.", "Pushes the face from the outside in."),
    ("Na direção deste eixo da peça.", "Along this axis of the part."),
    ("Inverter", "Reverse"),
    ("Troca o sentido. A seta no 3D mostra para onde vai.", "Flips the direction. The 3D arrow shows where it goes."),
    ("Estas faces não se movem em nenhuma direção, como soldadas numa parede.", "These faces do not move in any direction, as if welded to a wall."),
    ("Força total, dividida pela área das faces. Exemplo: 500 N é o peso de uns 50 kg.", "Total force, spread over the area of the faces. Example: 500 N is the weight of about 50 kg."),
    ("Empurra cada ponto da face, sempre de frente para ela. Exemplo: 1 MPa são 10 bar; um pneu de carro tem 0,2 MPa.", "Pushes every point of the face, always square to it. Example: 1 MPa is 10 bar; a car tire has 0.2 MPa."),
    ("Puxar em vez de empurrar", "Pull instead of push"),
    ("Vácuo do lado de fora: a face é puxada.", "Vacuum on the outside: the face is pulled."),
    ("Gravidade", "Gravity"),
    ("1 é a peça parada. Exemplo: 3 para uma peça que leva trancos de 3 vezes o próprio peso.", "1 is the part at rest. Example: 3 for a part that takes jolts of 3 times its own weight."),
    ("clique uma face no 3D", "click a face in 3D"),
    ("perdida", "lost"),
    ("Clique outra face no 3D para somar; clique de novo numa escolhida para tirar.", "Click another face in 3D to add it; click a chosen one again to remove it."),
    ("Corpo", "Body"),
    ("escolha", "choose"),
    ("A conta analisa um corpo de cada vez.", "The analysis takes one body at a time."),
    // ---- elemento
    ("Elemento", "Element"),
    ("Grosso", "Coarse"),
    ("Fino", "Fine"),
    ("Em mm", "In mm"),
    ("A peça é cortada em blocos pequenos, os elementos. Grosso responde rápido; fino demora mais e erra menos.", "The part is cut into small blocks, the elements. Coarse answers fast; fine takes longer and errs less."),
    ("Digite o lado do elemento.", "Type the element side."),
    ("Lado máximo do elemento. Exemplo: numa parede de 6 mm, use 3 mm para ter dois elementos na espessura.", "Maximum element side. Example: on a 6 mm wall, use 3 mm to get two elements across."),
    ("Medindo a espessura da peça…", "Measuring the part thickness…"),
    ("Elemento de até", "Element up to"),
    ("parede mais fina", "thinnest wall"),
    ("elemento(s) na espessura", "element(s) across the thickness"),
    ("Malha grosseira para a espessura: a tensão pode estar longe da real. Para dois elementos na parede, use", "Coarse mesh for the thickness: the stress may be far from the real one. For two elements across the wall, use"),
    ("Há um vão mais estreito que o elemento, e a conta pode colar os dois lados. Use menos de", "There is a gap narrower than the element, and the analysis may glue both sides. Use less than"),
    ("O elemento é maior que o menor raio de furo ou canto por dentro, de", "The element is larger than the smallest radius of a hole or inside corner,"),
    ("O pico de tensão ali sai menor que o real. Use até", "The stress peak there comes out lower than the real one. Use up to"),
    ("Há canto vivo por dentro da peça. A tensão ali cresce sem parar com elementos menores e nunca chega a um valor certo: arredonde o canto.", "There is a sharp inside corner. The stress there keeps growing with smaller elements and never settles: round the corner."),
    ("Não dá para confiar neste fator.", "This factor cannot be trusted."),
    ("O pico de tensão no furo ou no canto pode ser maior que o mostrado, e o fator real, menor. Veja o aviso no passo 4.", "The stress peak at the hole or corner may be higher than shown, and the real factor lower. See the warning in step 4."),
    // ---- o que falta
    ("A peça ainda não tem corpo sólido. Modele ou importe um corpo primeiro.", "The part has no solid body yet. Model or import a body first."),
    ("A peça tem mais de um corpo: escolha qual analisar.", "The part has more than one body: choose which one to analyze."),
    ("contra a face se anula aqui (a face dá a volta inteira, como um furo). Escolha X, Y ou Z.", "against the face cancels out here (the face goes all the way around, like a hole). Choose X, Y or Z."),
    ("Falta prender a peça: use Fixar e clique nas faces que não se movem.", "The part is not held: use Fix and click the faces that do not move."),
    ("Falta o que força a peça: use Força, Pressão ou Peso próprio.", "Nothing loads the part: use Force, Pressure or Self weight."),
    ("O material não tem módulo de elasticidade. Ligue Digitar valores e informe E.", "The material has no elastic modulus. Turn on Type values and enter E."),
    ("O coeficiente de Poisson deve ficar entre 0 e 0,49.", "The Poisson ratio must be between 0 and 0.49."),
    ("O material não tem tensão de escoamento definida. Ligue Digitar valores e informe o limite.", "The material has no defined yield stress. Turn on Type values and enter the limit."),
    ("O material não tem densidade, e o peso próprio precisa dela.", "The material has no density, and self weight needs it."),
    ("uma face não existe mais na peça. Tire o item em vermelho e escolha a face de novo.", "a face no longer exists in the part. Remove the item in red and choose the face again."),
    ("clique ao menos uma face no 3D.", "click at least one face in 3D."),
    ("A carga está só em faces fixas: ela vai direto para o apoio e a peça não sente nada.", "The load is only on fixed faces: it goes straight to the support and the part feels nothing."),
    ("Todas as cargas valem zero.", "All loads are zero."),
    ("A simulação analisa uma peça: abra uma peça primeiro.", "The simulation analyzes a part: open a part first."),
    // ---- cálculo
    ("Resolve o equilíbrio da peça. Você pode continuar trabalhando enquanto a conta roda.", "Solves the balance of the part. You can keep working while it runs."),
    ("Para a conta. O resultado anterior continua.", "Stops the analysis. The previous result stays."),
    ("Ainda não há resultado: use Calcular.", "There is no result yet: use Solve."),
    ("A peça ou o estudo mudou durante o cálculo, e ele foi cancelado.", "The part or the study changed during the analysis, and it was canceled."),
    ("o cálculo parou sem responder", "the analysis stopped without an answer"),
    ("Cálculo cancelado.", "Analysis canceled."),
    ("A superfície do corpo não está fechada: confira a peça em Reparo antes de simular.", "The body surface is not closed: check the part in Repair before simulating."),
    ("Elemento pequeno demais para esta peça: a conta passaria do limite de memória. Aumente o elemento.", "Element too small for this part: the analysis would exceed the memory limit. Increase the element."),
    ("Uma parte da peça não está ligada a nenhuma fixação e sairia voando. Prenda também essa parte.", "A portion of the part is not tied to any fixed face and would fly away. Hold that portion too."),
    ("O elemento é grande demais para esta peça. Diminua o elemento.", "The element is too large for this part. Make it smaller."),
    ("A conta não convergiu. Mude o tamanho do elemento ou confira se a peça está bem presa.", "The analysis did not converge. Change the element size or check that the part is well held."),
    // ---- resultado
    ("Aparece aqui e no 3D depois de Calcular.", "Appears here and in 3D after Solve."),
    ("Desatualizado: a peça, o material ou as cargas mudaram. Os números abaixo são do modelo anterior; calcule de novo.", "Out of date: the part, the material or the loads changed. The numbers below are from the previous model; solve again."),
    ("Fator de segurança", "Safety factor"),
    ("O material escoa no ponto mais carregado: a peça entorta de vez ali.", "The material yields at the most loaded point: the part bends for good there."),
    ("Aguenta, com pouca folga.", "It holds, with little margin."),
    ("Fica abaixo do escoamento.", "It stays below yield."),
    ("O mínimo aceito vem da norma do seu produto.", "The accepted minimum comes from your product standard."),
    ("Maior tensão", "Highest stress"),
    ("Maior deslocamento", "Largest displacement"),
    ("Soma das cargas", "Sum of loads"),
    ("Força total em X, Y e Z.", "Total force in X, Y and Z."),
    ("Soma das reações", "Sum of reactions"),
    ("O que os apoios devolvem. Tem de ser igual às cargas, com o sinal trocado.", "What the supports push back. It must equal the loads, with the opposite sign."),
    ("Diferença", "Difference"),
    ("Diferença entre cargas e reações, em força e em momento. Perto de zero, a conta fechou.", "Difference between loads and reactions, in force and moment. Near zero, the balance closed."),
    ("A maior tensão está na borda da face presa. Ali a conta exagera, e cresce sem parar com elementos menores.", "The highest stress is at the edge of the held face. The analysis exaggerates there, and it keeps growing with smaller elements."),
    ("Longe da fixação, a maior é", "Away from the fixed face, the highest is"),
    ("Os elementos não cobrem a peça inteira: o volume difere em", "The elements do not cover the whole part: the volume differs by"),
    ("Mostrar no 3D", "Show in 3D"),
    ("Pinta a peça com o resultado. Desligado, volta a peça com as cargas.", "Paints the part with the result. Off, the part with the loads comes back."),
    ("Tensão de von Mises", "Von Mises stress"),
    ("Deslocamentos", "Displacements"),
    ("Tensão de von Mises: junta todos os esforços do ponto num número só, para comparar com o escoamento do material.", "Von Mises stress: combines all the stresses at the point into one number, to compare with the material yield."),
    ("Quanto cada ponto saiu do lugar, em mm.", "How far each point moved, in mm."),
    ("Escoamento dividido pela tensão do ponto. Abaixo de 1 o material escoa ali; 2 quer dizer que aguenta o dobro da carga.", "Yield divided by the stress at the point. Below 1 the material yields there; 2 means it holds twice the load."),
    ("Tamanho real", "True size"),
    ("Mostra a deformação sem aumentar. Quase sempre é pequena demais para ver.", "Shows the deformation without magnifying. It is almost always too small to see."),
    ("Animar", "Animate"),
    ("Vai e volta da peça parada à peça carregada.", "Goes back and forth from the resting part to the loaded part."),
    ("Contorno original", "Original outline"),
    ("Deixa as arestas da peça sem carga, para comparar.", "Keeps the edges of the unloaded part, to compare."),
    ("Deformação aumentada", "Deformation magnified"),
    ("máx.", "max."),
    ("mín.", "min."),
    ("O resultado mudou com a malha?", "Did the result change with the mesh?"),
    ("A conta só merece confiança quando diminuir o elemento quase não muda a resposta.", "The analysis is only trustworthy when a smaller element barely changes the answer."),
    ("Longe do apoio", "Away from support"),
    ("Refinar e comparar", "Refine and compare"),
    ("Calcula de novo com o elemento 30 % menor e põe a nova linha na tabela.", "Solves again with an element 30 % smaller and adds the new row to the table."),
    ("elementos", "elements"),
    ("nós", "nodes"),
    ("Com uma conta só não dá para saber. Use Refinar e comparar.", "One run is not enough to tell. Use Refine and compare."),
    ("Mudou menos de 5 %: o resultado estabilizou.", "It changed less than 5 %: the result settled."),
    ("O deslocamento e a tensão longe do apoio estabilizaram; só o pico junto da fixação ainda muda.", "The displacement and the stress away from the support settled; only the peak next to the fixed face still changes."),
    ("O deslocamento estabilizou, mas a tensão continua subindo. Refine mais; se não parar de subir, há um canto vivo por dentro: arredonde o canto.", "The displacement settled, but the stress keeps rising. Refine more; if it does not stop, there is a sharp inside corner: round it."),
    ("Ainda muda mais de 5 %: refine de novo.", "It still changes more than 5 %: refine again."),
    // ---- curso e mapa
    ("A peça aguenta? Prender, carregar, calcular e conferir o resultado.", "Does the part hold? Fix, load, solve and check the result."),
    ("Prender a peça", "Holding the part"),
    ("Sem apoio a peça sairia voando: o primeiro passo é dizer onde ela está presa.", "Without support the part would fly away: the first step is to say where it is held."),
    ("Abra o estudo e leia os passos do painel.", "Open the study and read the steps in the panel."),
    ("Use Fixar e clique na face de trás, a que encosta na parede.", "Use Fix and click the back face, the one against the wall."),
    ("Aplicar a carga", "Applying the load"),
    ("Força, pressão e peso dizem o que empurra a peça.", "Force, pressure and weight say what pushes the part."),
    ("Use Força, clique na face da ponta do braço e digite 500 N.", "Use Force, click the face at the tip of the arm and type 500 N."),
    ("Troque a direção para Z e ligue Inverter: a seta passa a apontar para baixo.", "Change the direction to Z and turn on Reverse: the arrow now points down."),
    ("Calcular e ler o resultado", "Solving and reading the result"),
    ("O fator de segurança compara a maior tensão com o escoamento do material.", "The safety factor compares the highest stress with the material yield."),
    ("Prenda a face de trás e ponha uma força na ponta.", "Hold the back face and put a force at the tip."),
    ("Calcule, espere a peça ficar colorida e leia o fator de segurança: abaixo de 1, a peça entorta de vez.", "Solve, wait for the part to turn colored and read the safety factor: below 1, the part bends for good."),
    ("Conferir antes de confiar", "Check before you trust"),
    ("Todo resultado muda com o tamanho do elemento; o bom é o que parou de mudar.", "Every result changes with the element size; the good one is the one that stopped changing."),
    ("Confira se a soma das reações é igual à das cargas, com o sinal trocado.", "Check that the sum of reactions equals the loads, with the opposite sign."),
    ("Use Refinar e comparar até a tensão mudar menos de 5 %.", "Use Refine and compare until the stress changes less than 5 %."),
    ("Da peça pronta à resposta: ela aguenta a carga?", "From the finished part to the answer: does it hold the load?"),
    ("Abrir o estudo, conferir o material e prender as faces de apoio.", "Open the study, check the material and hold the support faces."),
    ("Aplicar força, pressão e o peso da própria peça.", "Apply force, pressure and the weight of the part itself."),
    ("Calcular e ver tensão, deslocamento e segurança no 3D.", "Solve and see stress, displacement and safety in 3D."),
    ("Comparar cargas com reações e refinar até a resposta parar de mudar.", "Compare loads with reactions and refine until the answer stops changing."),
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

    /// Todo texto fixo do painel, da barra e do curso tem inglês.
    #[test]
    fn textos_do_painel_tem_traducao() {
        let fontes = [include_str!("simulacao_ui.rs"), include_str!("simulacao.rs")];
        let mut faltam = vec![];
        for f in fontes {
            let f = f.split("#[cfg(test)]").next().unwrap();
            for trecho in f.split("tr(\"").skip(1) {
                let t = trecho.split('"').next().unwrap();
                if !crate::i18n::tem_traducao(t) && !["E"].contains(&t) {
                    faltam.push(t.to_string());
                }
            }
        }
        for c in fenkra_core::materiais::MATERIAIS.iter().filter_map(|m| fenkra_simulacao::mecanica(m.nome)).map(|m| m.condicao).filter(|c| !c.is_empty()) {
            if !crate::i18n::tem_traducao(c) {
                faltam.push(c.into());
            }
        }
        assert!(faltam.is_empty(), "sem tradução: {faltam:#?}");
    }
}
