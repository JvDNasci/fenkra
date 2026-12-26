// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções da vibração, do calor (B194), das metas, do domínio de fluido e do caso OpenFOAM (B196, B161).

pub static TEXTOS: &[(&str, &str)] = &[
    // ---- vibração e calor (B194)
    ("Falta informar:", "Missing:"),
    ("módulo de elasticidade", "elastic modulus"),
    ("densidade", "density"),
    ("tamanho do elemento", "element size"),
    ("tamanho do elemento ou número de modos", "element size or number of modes"),
    ("coeficiente de dilatação", "expansion coefficient"),
    ("condutividade térmica", "thermal conductivity"),
    ("face em cada condição de calor", "a face in each heat condition"),
    ("uma temperatura imposta ou convecção", "a prescribed temperature or convection"),
    ("uma temperatura imposta ou convecção em cada parte da peça", "a prescribed temperature or convection in each portion of the part"),
    ("temperatura", "temperature"),
    ("Temperatura", "Temperature"),
    ("Ar ou líquido", "Air or liquid"),
    ("face(s)", "face(s)"),
    ("Usar faces selecionadas", "Use selected faces"),
    ("Troca as faces desta condição pelas que estão selecionadas no 3D.", "Replaces the faces of this condition with the ones selected in 3D."),
    ("A face fica sempre nesta temperatura. Exemplo: 100 para água fervendo do outro lado.", "The face always stays at this temperature. Example: 100 for boiling water on the other side."),
    ("Calor", "Heat"),
    ("Calor total que entra pelas faces; negativo sai. Exemplo: 60 W é uma lâmpada antiga.", "Total heat entering through the faces; negative leaves. Example: 60 W is an old light bulb."),
    ("Troca", "Exchange"),
    ("Quanto o ar ou o líquido tira de calor de cada m² por grau. Muda muito com o vento e o fluido: use o valor da sua norma ou de um ensaio.", "How much heat the air or liquid takes from each m² per degree. It changes a lot with wind and fluid: use the value from your standard or from a test."),
    ("Temperatura do ar ou do líquido longe da peça. Exemplo: 25.", "Temperature of the air or liquid far from the part. Example: 25."),
    ("Selecione faces no 3D e use Usar faces selecionadas. As anteriores não existem mais ou nenhuma foi escolhida.", "Select faces in 3D and use Use selected faces. The previous ones no longer exist or none was chosen."),
    ("Só a temperatura: a tensão não vê a face que só encosta. Desmarque Só encosta para calcular a tensão.", "Temperature only: the stress does not see a face that rests only. Clear Rests only to compute the stress."),
    ("Digite a troca de calor com o fluido.", "Enter the heat exchange with the fluid."),
    ("coeficiente de convecção", "convection coefficient"),
    ("Temperatura do fluido", "Fluid temperature"),
    ("Vibração", "Vibration"),
    ("Calcular temperatura", "Solve temperature"),
    ("Calcular frequências", "Solve frequencies"),
    ("As frequências em que a peça balança sozinha. Motor ou vento batendo numa delas faz a peça vibrar cada vez mais.", "The frequencies at which the part swings on its own. A motor or wind hitting one of them makes the part vibrate more and more."),
    ("Modos", "Modes"),
    ("Quantas frequências procurar, da mais baixa para a mais alta. Exemplo: 6.", "How many frequencies to look for, from lowest to highest. Example: 6."),
    ("Sem fixação, a peça é calculada solta, como pendurada por um fio.", "With no support, the part is solved free, as if hanging from a string."),
    ("Uma fixação está incompleta: acerte o passo 2 antes.", "A support is incomplete: fix step 2 first."),
    ("O material precisa de módulo de elasticidade e de densidade.", "The material needs an elastic modulus and a density."),
    ("Usa o material, as fixações e o elemento do estudo. As cargas não entram.", "Uses the material, supports and element of the study. Loads are not included."),
    ("Desatualizado: a peça ou o estudo mudou. Calcule de novo.", "Out of date: the part or the study changed. Solve again."),
    ("Mostra no 3D como a peça se mexe nesta frequência. O tamanho do movimento é só para ver.", "Shows in 3D how the part moves at this frequency. The size of the motion is only for viewing."),
    ("movimento(s) livre(s), sem deformar, ficaram fora da lista: a peça não está presa neles.", "free motion(s), without deforming, were left out of the list: the part is not held against them."),
    ("Conta sem amortecimento e sem as peças vizinhas. Fuja da frequência do motor com folga.", "Solved without damping and without the neighboring parts. Stay well away from the motor frequency."),
    ("A temperatura da peça depois que ela para de mudar, e a tensão que a dilatação causa.", "The part temperature after it stops changing, and the stress caused by expansion."),
    ("Cria o estudo de calor desta peça.", "Creates the heat study of this part."),
    ("Condutividade", "Conductivity"),
    ("Quanto o material deixa o calor passar. Veja no certificado do fornecedor. Exemplo: aço inox 304, perto de 15.", "How much the material lets heat through. See the supplier certificate. Example: 304 stainless steel, about 15."),
    ("Dilatação", "Expansion"),
    ("Quanto 1 m cresce por grau, em milésimos de mm. Exemplo: aço carbono, perto de 12.", "How much 1 m grows per degree, in thousandths of a mm. Example: carbon steel, about 12."),
    ("Montada a", "Assembled at"),
    ("Temperatura em que a peça foi presa, sem tensão. Exemplo: 20.", "Temperature at which the part was fixed, with no stress. Example: 20."),
    ("Valores sugeridos para o material da peça. Confira no certificado.", "Suggested values for the part material. Check the certificate."),
    ("+ Temperatura", "+ Temperature"),
    ("Faces numa temperatura conhecida. Selecione as faces no 3D antes.", "Faces at a known temperature. Select the faces in 3D first."),
    ("+ Calor", "+ Heat"),
    ("Calor que entra, em watts. Selecione as faces no 3D antes.", "Heat coming in, in watts. Select the faces in 3D first."),
    ("+ Ar ou líquido", "+ Air or liquid"),
    ("Faces que trocam calor com um fluido. Selecione as faces no 3D antes.", "Faces that exchange heat with a fluid. Select the faces in 3D first."),
    ("Face sem condição não troca calor.", "A face with no condition exchanges no heat."),
    ("Só a temperatura: para a tensão, prenda a peça no passo 2 e informe a dilatação e o módulo de elasticidade.", "Temperature only: for stress, hold the part in step 2 and enter the expansion and the elastic modulus."),
    ("Usa o elemento e as fixações do estudo. As cargas do passo 3 não entram.", "Uses the element and supports of the study. The loads of step 3 are not included."),
    ("Tensão térmica até", "Thermal stress up to"),
    ("Pinta a peça pela temperatura.", "Colors the part by temperature."),
    ("Pinta a peça pela tensão de von Mises que a dilatação causa, sem as cargas.", "Colors the part by the von Mises stress caused by expansion, without the loads."),
    ("O calor que entra e o que sai não fecham: diferença de", "Heat in and heat out do not match: difference of"),
    ("Regime parado, propriedades fixas e sem radiação. Não mostra quanto tempo a peça leva para esquentar.", "Steady state, fixed properties and no radiation. It does not show how long the part takes to heat up."),
    ("Viga em balanço: frequência", "Cantilever beam: frequency"),
    ("Viga biapoiada: frequência", "Simply supported beam: frequency"),
    ("Barra: calor que passa", "Bar: heat through it"),
    ("Parede com ar: temperatura", "Wall with air: temperature"),
    ("Barra presa e aquecida: tensão", "Held and heated bar: stress"),
    ("Viga de 200 mm, seção 10 × 20 mm, presa numa ponta: 1,8751²/2π · √(EI/ρAL⁴), no lado fino.", "Beam of 200 mm, 10 × 20 mm section, held at one end: 1.8751²/2π · √(EI/ρAL⁴), on the thin side."),
    ("Vão de 400 mm, seção 10 × 20 mm: π/2 · √(EI/ρAL⁴), no lado fino.", "Span of 400 mm, 10 × 20 mm section: π/2 · √(EI/ρAL⁴), on the thin side."),
    ("Barra de 100 × 10 × 10 mm, 50 W/(m·K), de 100 °C a 20 °C: kAΔT/L.", "Bar of 100 × 10 × 10 mm, 50 W/(m·K), from 100 °C to 20 °C: kAΔT/L."),
    ("Parede de 20 mm, 15 W/(m·K), 100 °C de um lado e ar a 20 °C com 25 W/(m²·K) do outro: resistências em série.", "Wall of 20 mm, 15 W/(m·K), 100 °C on one side and air at 20 °C with 25 W/(m²·K) on the other: resistances in series."),
    ("Barra presa nas duas pontas e aquecida 100 °C, com 12 µm/(m·K): EαΔT.", "Bar held at both ends and heated by 100 °C, with 12 µm/(m·K): EαΔT."),
    // ---- metas, domínio de fluido e OpenFOAM (B196, B161)
    ("aresta(s) livre(s): a superfície da peça não fecha. Confira a peça em Reparo.", "free edge(s): the part surface is not closed. Check the part in Repair."),
    ("Abertura", "Opening"),
    ("a borda não é um contorno plano e fechado, e não dá para tampar. Deixe a boca reta, num dos lados da peça.", "the rim is not a flat closed outline and cannot be capped. Make the mouth flat, on one side of the part."),
    ("há uma peça no meio da boca. Esta versão só tampa boca livre.", "there is a body in the middle of the mouth. This version only caps a clear mouth."),
    ("O fluido escapa por uma abertura que a grade não achou. Use uma grade mais fina ou feche o furo.", "The fluid escapes through an opening the grid did not find. Use a finer grid or close the hole."),
    ("Não achei um ponto dentro do fluido. A passagem é fina demais.", "No point found inside the fluid. The passage is too thin."),
    ("Escolha a entrada e a saída no passo 2.", "Choose the inlet and the outlet in step 2."),
    ("Limites que o resultado precisa respeitar. Depois de calcular, cada meta diz se foi atendida.", "Limits the result must respect. After solving, each goal says whether it was met."),
    ("O que a meta mede.", "What the goal measures."),
    ("no máximo", "at most"),
    ("O valor não pode passar do limite.", "The value cannot go past the limit."),
    ("no mínimo", "at least"),
    ("O valor precisa chegar ao limite.", "The value must reach the limit."),
    ("O limite da meta. Exemplo: queda de no máximo 500 Pa.", "The goal limit. Example: a drop of at most 500 Pa."),
    ("Tirar a meta", "Remove the goal"),
    ("Calcule para saber.", "Solve to find out."),
    ("Sem resposta: o resultado tem aviso, ou esta medida não existe neste caminho.", "No answer: the result has a warning, or this measure does not exist on this path."),
    ("Atende", "Met"),
    ("Não atende", "Not met"),
    ("+ Meta", "+ Goal"),
    ("Acrescenta um limite de pressão, vazão, força ou velocidade.", "Adds a limit on pressure, flow rate, force or speed."),
    ("Metas", "Goals"),
    ("Domínio de fluido e OpenFOAM", "Fluid domain and OpenFOAM"),
    ("O espaço que o fluido ocupa, fechado com tampas nas bocas.", "The space the fluid fills, closed with caps on the mouths."),
    ("Superfície estanque: nenhuma aresta livre.", "Watertight surface: no free edge."),
    ("Espere a grade do passo 3.", "Wait for the grid of step 3."),
    ("Volume do fluido", "Fluid volume"),
    ("Medido na superfície da peça e nas tampas, não na grade.", "Measured on the part surface and the caps, not on the grid."),
    ("entrada", "inlet"),
    ("saída(s)", "outlet(s)"),
    ("tampa(s)", "cap(s)"),
    ("Gravar domínio (STL)", "Write domain (STL)"),
    ("Grava a superfície do fluido em metros, com um nome para cada parte: entrada, saídas, tampas e parede.", "Writes the fluid surface in meters, with a name for each portion: inlet, outlets, caps and wall."),
    ("Experimental", "Experimental"),
    ("Experimental porque o caso gravado ainda não foi rodado e conferido por nós contra uma resposta conhecida.", "Experimental because we have not yet run the written case and checked it against a known answer."),
    ("OpenFOAM encontrado em", "OpenFOAM found in"),
    ("OpenFOAM não encontrado neste computador. Você pode gravar o caso assim mesmo e rodar em outro, ou instalar o programa e procurar de novo.", "OpenFOAM not found on this computer. You can still write the case and run it on another one, or install the program and search again."),
    ("Procurar de novo", "Search again"),
    ("Procura outra vez o programa. Instalação dentro do WSL ou de um contêiner não aparece aqui.", "Searches for the program again. An installation inside WSL or a container does not show up here."),
    ("Turbulento (k-ω SST)", "Turbulent (k-ω SST)"),
    ("Liga o modelo de turbulência no caso gravado. Sugerido com Reynolds acima de 2300, que é onde o tubo redondo deixa de ser calmo.", "Turns on the turbulence model in the written case. Suggested with Reynolds above 2300, where a round pipe stops being calm."),
    ("Gravar caso OpenFOAM", "Write OpenFOAM case"),
    ("Cria uma pasta nova com a malha, o fluido, as condições e um LEIA-ME que diz como rodar. O Fenkra não roda o programa.", "Creates a new folder with the mesh, the fluid, the conditions and a LEIA-ME file that says how to run it. Fenkra does not run the program."),
    ("fluido", "fluid"),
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

    /// Todo texto fixo das duas telas tem inglês: frases entre aspas com espaço ou acento.
    #[test]
    fn textos_das_telas_tem_traducao() {
        let mut faltam = vec![];
        for f in [include_str!("simulacao_fisica_ui.rs"), include_str!("escoamento_dominio_ui.rs")] {
            let f = f.split("#[cfg(test)]").next().unwrap();
            for t in f.split("tr(\"").skip(1).filter_map(|x| x.split('"').next()) {
                if !crate::i18n::tem_traducao(t) {
                    faltam.push(t.to_string());
                }
            }
        }
        for t in ["+ Temperatura", "+ Calor", "+ Ar ou líquido", "Queda de pressão", "Vazão", "Força na peça", "Maior velocidade", "Faces numa temperatura conhecida. Selecione as faces no 3D antes.", "Calor que entra, em watts. Selecione as faces no 3D antes.", "Faces que trocam calor com um fluido. Selecione as faces no 3D antes."] {
            if !crate::i18n::tem_traducao(t) {
                faltam.push(t.into());
            }
        }
        assert!(faltam.is_empty(), "sem tradução: {faltam:#?}");
    }
}
