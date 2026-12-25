// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções da bancada Compósitos (B622), à parte de `i18n.rs`.

pub static TEXTOS: &[(&str, &str)] = &[
    // ---- barra
    ("Compósitos", "Composites"),
    ("Molde e camadas", "Mold and layers"),
    ("Corte e fibras", "Section and fibers"),
    ("Livro e sólido", "Layup book and solid"),
    ("Superfície do molde e direção de 0°", "Mold surface and 0° direction"),
    ("Clique a superfície em que a primeira camada encosta. Confira a seta do 0° no 3D e siga os passos do painel. O laminado fica guardado na peça.", "Click the surface the first layer touches. Check the 0° arrow in 3D and follow the panel steps. The laminate is stored in the part."),
    ("Acrescentar uma camada", "Add a layer"),
    ("Entra depois da escolhida na lista, com o mesmo material. Ajuste o ângulo e o contorno. Exemplo: 45° só no reforço em volta de um furo.", "It goes after the one selected in the list, with the same material. Set the angle and the outline. Example: 45° only in the reinforcement around a hole."),
    ("Corte do laminado", "Laminate section"),
    ("Ver as camadas em corte", "See the layers in section"),
    ("Corta o molde ao longo do 0° com a espessura aumentada. Veja onde o reforço começa e termina.", "Cuts the mold along 0° with the thickness enlarged. See where the reinforcement starts and ends."),
    ("Fibras", "Fibers"),
    ("Ver a direção das fibras", "See the fiber direction"),
    ("Mostra a camada escolhida assentada no molde. Ligue o mapa de cisalhamento no painel para achar onde ela pode enrugar.", "Shows the selected layer laid on the mold. Turn on the shear map in the panel to find where it may wrinkle."),
    ("Livro de camadas", "Layup book"),
    ("Ordem de laminação e cortes para imprimir", "Layup order and cut patterns to print"),
    ("Grava uma página com a ordem, os materiais, os ângulos, a massa e a figura de cada corte. O DXF de cada camada fica no painel.", "Saves a page with the order, materials, angles, mass and a picture of each cut pattern. The DXF of each layer is in the panel."),
    ("Sólido do laminado", "Laminate solid"),
    ("Engrossar o molde com o laminado", "Thicken the mold with the laminate"),
    ("Cria um corpo com a espessura das camadas que cobrem o molde inteiro. Mudou o laminado? Use de novo para atualizar.", "Creates a body with the thickness of the layers that cover the whole mold. Laminate changed? Use it again to update."),
    ("Peças de fibra: camadas sobre um molde, corte, massa e livro de camadas.", "Fiber parts: layers on a mold, section, mass and layup book."),
    ("O laminado usa uma peça: abra uma peça primeiro.", "The laminate uses a part: open a part first."),
    ("O laminado ainda não está pronto: veja no painel o que falta.", "The laminate is not ready yet: see in the panel what is missing."),
    ("Seção para o CalculiX", "Section for CalculiX"),
    ("Materiais, orientações e a pilha de cada zona, para incluir numa análise de casca. A malha e os conjuntos ZONA são seus.", "Materials, orientations and the stack of each zone, to include in a shell analysis. The mesh and the ZONA sets are yours."),
    ("laminado", "laminate"),
    ("O molde não tem superfície.", "The mold has no surface."),
    // ---- começo
    ("Monte uma peça de fibra camada por camada sobre uma superfície.", "Build a fiber part layer by layer on a surface."),
    ("Clique a superfície do molde e veja para onde aponta o 0°.", "Click the mold surface and see where 0° points."),
    ("Monte a lista de camadas: material, ângulo e contorno.", "Build the layer list: material, angle and outline."),
    ("Veja o corte e a direção das fibras.", "See the section and the fiber direction."),
    ("Confira espessura, massa e rigidez de cada zona.", "Check thickness, mass and stiffness of each zone."),
    ("Grave o livro de camadas e o DXF de cada corte.", "Save the layup book and the DXF of each cut pattern."),
    ("Cria um laminado de carbono com camadas a 0°, 45°, −45° e 90°, espelhado.", "Creates a carbon laminate with layers at 0°, 45°, −45° and 90°, mirrored."),
    ("Abre um painel curvo com reforço local, já laminado.", "Opens a curved panel with a local reinforcement, already laid up."),
    ("Painel curvo", "Curved panel"),
    ("Painel de carbono com reforço local, já laminado", "Carbon panel with a local reinforcement, already laid up"),
    ("Contorno do reforço", "Reinforcement outline"),
    ("Laminado", "Laminate"),
    // ---- passo 1
    ("Molde", "Mold"),
    ("clique uma superfície no 3D", "click a surface in 3D"),
    ("Clique outra superfície para somar; clique de novo numa escolhida para tirar.", "Click another surface to add it; click a selected one again to remove it."),
    ("Escolher no 3D", "Pick in 3D"),
    ("Ligado, cada superfície clicada entra na lista ou sai dela. Desligue para clicar sem mudar o molde.", "When on, each clicked surface joins or leaves the list. Turn it off to click without changing the mold."),
    ("As camadas crescem para o outro lado da superfície.", "The layers grow to the other side of the surface."),
    ("Direção de referência: o eixo da peça deitado sobre o molde. Todo ângulo é contado a partir dela, na seta do 3D.", "Reference direction: the part axis laid on the mold. Every angle is counted from it, shown by the 3D arrow."),
    ("Gira o 0° sobre o molde. Exemplo: 15 quando a peça trabalha torta em relação ao eixo.", "Turns 0° on the mold. Example: 15 when the part works at a slant to the axis."),
    ("centro do molde", "mold center"),
    ("Começo", "Start point"),
    ("Ponto em que a camada encosta primeiro. A partir dele ela é assentada para os lados, e o cisalhamento cresce com a distância.", "Point the layer touches first. From there it is laid outwards, and the shear grows with the distance."),
    ("Usar o clique", "Use the click"),
    ("Clique um ponto do molde no 3D, com Escolher no 3D desligado, e use este botão.", "Click a point of the mold in 3D, with Pick in 3D off, and use this button."),
    ("Volta ao centro do molde.", "Goes back to the mold center."),
    // ---- passo 2
    ("Espelhar a lista", "Mirror the list"),
    ("A lista é a metade de baixo e se repete ao contrário por cima. A peça não empena ao curar.", "The list is the lower half and repeats in reverse on top. The part does not warp when curing."),
    ("Espelhar, com a última única", "Mirror, last one single"),
    ("Espelha tudo menos a última camada, que fica uma vez só no meio. Exemplo: núcleo de espuma entre duas peles.", "Mirrors everything except the last layer, which stays once in the middle. Example: foam core between two skins."),
    ("Lista inteira", "Full list"),
    ("A lista é a pilha inteira, da que encosta no molde à última.", "The list is the whole stack, from the one touching the mold to the last."),
    ("camadas ao todo", "layers in total"),
    ("camadas", "layers"),
    ("Reforço local", "Local reinforcement"),
    ("A primeira encosta no molde.", "The first one touches the mold."),
    ("Desligada, a camada continua na lista e sai da conta.", "When off, the layer stays in the list and leaves the calculation."),
    ("Acrescenta uma camada depois da escolhida, com o mesmo material.", "Adds a layer after the selected one, with the same material."),
    ("Repete a camada escolhida logo depois dela.", "Repeats the selected layer right after it."),
    ("Leva para mais perto do molde.", "Moves it closer to the mold."),
    ("Leva para mais longe do molde.", "Moves it away from the mold."),
    ("Tira a camada escolhida da lista.", "Removes the selected layer from the list."),
    ("Vai no livro de camadas e no DXF. Exemplo: Pele externa 1.", "Goes in the layup book and the DXF. Example: Outer skin 1."),
    ("Direção da fibra a partir do 0°. Exemplo: 45 para resistir a torção.", "Fiber direction from 0°. Example: 45 to resist torsion."),
    ("Ângulo de costume.", "Common angle."),
    ("Material desta camada. Os números dele ficam em Dados do material, logo abaixo.", "Material of this layer. Its numbers are in Material data, just below."),
    ("Molde inteiro", "Whole mold"),
    ("Até onde a camada vai. Para um reforço, desenhe um sketch fechado num plano em frente ao molde: ele é levado à superfície pela normal do plano.", "How far the layer goes. For a reinforcement, draw a closed sketch on a plane in front of the mold: it is projected to the surface along the plane normal."),
    // ---- material
    ("Material de exemplo: troque os números pelos da ficha do fornecedor antes de usar o resultado.", "Example material: replace the numbers with the supplier data sheet before using the result."),
    ("Dados do material", "Material data"),
    ("Nome do material. Exemplo: Carbono 200 g/m² do fornecedor.", "Material name. Example: Supplier carbon 200 g/m²."),
    ("Unidirecional", "Unidirectional"),
    ("Tecido", "Woven"),
    ("Unidirecional tem fibra numa direção; tecido, em duas; núcleo é espuma, colmeia ou madeira entre as peles.", "Unidirectional has fibers in one direction; woven, in two; core is foam, honeycomb or wood between the skins."),
    ("Espessura curada", "Cured thickness"),
    ("De uma camada, depois de curada. Exemplo: 0,2.", "Of one layer, after curing. Example: 0.2."),
    ("Do laminado curado, fibra e resina. Exemplo: carbono com epóxi, perto de 1,6.", "Of the cured laminate, fiber and resin. Example: carbon with epoxy, about 1.6."),
    ("E na fibra", "E along fiber"),
    ("Rigidez na direção da fibra. Exemplo: carbono unidirecional, perto de 130000.", "Stiffness along the fiber. Example: unidirectional carbon, about 130000."),
    ("E atravessado", "E across fiber"),
    ("Rigidez atravessada à fibra. Exemplo: carbono unidirecional, perto de 9000.", "Stiffness across the fiber. Example: unidirectional carbon, about 9000."),
    ("G no plano", "In-plane G"),
    ("Rigidez ao cisalhamento no plano da camada. Exemplo: 5000.", "Shear stiffness in the layer plane. Example: 5000."),
    ("Quanto a camada afina atravessada quando se puxa na fibra. Exemplo: 0,3.", "How much the layer narrows across when pulled along the fiber. Example: 0.3."),
    ("Fibra gira sem rugas até", "Fiber turns without wrinkles up to"),
    ("Acima deste ângulo o 3D avisa que a camada pode enrugar. Exemplo: 30 num tecido comum. Tire do ensaio do seu tecido.", "Above this angle the 3D view warns that the layer may wrinkle. Example: 30 for a common fabric. Take it from a test of your fabric."),
    ("Limite de giro", "Turn limit"),
    ("Acima deste ângulo a camada não assenta: corte em duas ou mude o começo. Exemplo: 45.", "Above this angle the layer does not lie down: cut it in two or change the start point. Example: 45."),
    ("Resistências, em MPa. Zero é sem dado: a conta mostra a tensão e não dá fator de segurança.", "Strengths, in MPa. Zero means no data: the stress is shown without a safety factor."),
    ("Tração na fibra", "Tension along fiber"),
    ("Compressão na fibra", "Compression along fiber"),
    ("Tração atravessada", "Tension across fiber"),
    ("Compressão atravessada", "Compression across fiber"),
    ("Cisalhamento no plano", "In-plane shear"),
    ("Da ficha do fornecedor ou do seu ensaio. Exemplo: 1500. Zero é sem dado.", "From the supplier data sheet or your own test. Example: 1500. Zero means no data."),
    ("Conferi os números", "I checked the numbers"),
    ("Tira o aviso de exemplo deste material.", "Removes the example warning from this material."),
    ("E1, E2 e G12 precisam ser maiores que zero.", "E1, E2 and G12 must be greater than zero."),
    ("A espessura da camada precisa ser maior que zero.", "The layer thickness must be greater than zero."),
    ("A densidade precisa ser maior que zero.", "The density must be greater than zero."),
    ("O coeficiente de Poisson não é possível com estes módulos.", "The Poisson ratio is not possible with these moduli."),
    ("Carbono/epóxi unidirecional 190 g/m²", "Carbon/epoxy unidirectional 190 g/m²"),
    ("Carbono/epóxi tecido tela 193 g/m²", "Carbon/epoxy plain weave 193 g/m²"),
    ("Vidro/epóxi unidirecional (exemplo)", "Glass/epoxy unidirectional (example)"),
    ("Vidro/epóxi tecido (exemplo)", "Glass/epoxy woven (example)"),
    ("Núcleo de espuma (exemplo)", "Foam core (example)"),
    // ---- passo 3
    ("Uma coluna por zona, com a espessura aumentada. O risco mostra o ângulo da fibra. Clique numa coluna para ver os números dela.", "One column per zone, with the thickness enlarged. The hatch shows the fiber angle. Click a column to see its numbers."),
    ("Aparece aqui e no 3D quando o molde e as camadas estiverem prontos.", "Appears here and in 3D when the mold and the layers are ready."),
    ("Desenha o laminado sobre o molde.", "Draws the laminate on the mold."),
    ("Só a camada escolhida na lista, com a direção das fibras.", "Only the layer selected in the list, with the fiber direction."),
    ("Separadas", "Exploded"),
    ("A pilha inteira, uma camada afastada da outra.", "The whole stack, with the layers apart."),
    ("Corta o molde ao longo do 0°, no começo da laminação, com a espessura aumentada.", "Cuts the mold along 0°, at the layup start point, with the thickness enlarged."),
    ("Mapa de cisalhamento", "Shear map"),
    ("Quanto a fibra girou para assentar na curva. Verde assenta, aviso pode enrugar, erro não assenta.", "How much the fiber turned to lie on the curve. Green lies down, warning may wrinkle, error does not lie down."),
    ("Maior giro da fibra nesta camada:", "Largest fiber turn in this layer:"),
    ("Passa do limite: corte a camada em duas ou mude o começo.", "Past the limit: cut the layer in two or change the start point."),
    ("Pode enrugar.", "It may wrinkle."),
    ("Ali ela engrossa para", "There it thickens to"),
    ("O contorno desta camada não passa pelo molde: ela não entra em lugar nenhum.", "The outline of this layer misses the mold: it is not laid anywhere."),
    ("O molde não tem borda aqui, então não há corte plano. Divida a superfície.", "The mold has no edge here, so there is no flat pattern. Split the surface."),
    ("A camada não chega a uma parte do molde sem dobrar. Mude o começo ou divida a camada.", "The layer does not reach part of the mold without folding. Change the start point or split the layer."),
    ("O molde dá a volta e a camada passaria por cima dela mesma. Divida a superfície.", "The mold goes all the way around and the layer would overlap itself. Split the surface."),
    ("O 0° fura o molde de frente no começo da laminação. Escolha outro eixo.", "0° points straight into the mold at the start point. Choose another axis."),
    ("A curvatura é forte demais para assentar a camada a partir deste começo. Escolha outro.", "The curvature is too strong to lay the layer from this start point. Choose another."),
    // ---- passo 4
    ("Clique no 3D a superfície do molde: é nela que a primeira camada encosta.", "Click the mold surface in 3D: the first layer touches it."),
    ("Não achei mais a superfície", "Could not find surface"),
    ("Tire da lista e escolha de novo.", "Remove it from the list and pick it again."),
    ("Acrescente ao menos uma camada ligada.", "Add at least one layer that is on."),
    ("o sketch do contorno não existe mais ou não tem curvas. Escolha outro.", "the outline sketch no longer exists or has no curves. Choose another."),
    ("o contorno do sketch não fecha. Feche as curvas ou marque as sobras como construção.", "the sketch outline is not closed. Close the curves or mark the extra ones as construction."),
    ("o material não está mais na lista. Escolha outro.", "the material is no longer in the list. Choose another."),
    ("A superfície escolhida não tem área.", "The selected surface has no area."),
    ("São contornos diferentes demais: use até 64.", "Too many different outlines: use up to 64."),
    ("A conta não terminou. Mude algo no laminado para tentar de novo.", "The calculation did not finish. Change something in the laminate to try again."),
    ("Atualizando…", "Updating…"),
    ("Área de cada camada sobre o molde vezes a espessura e a densidade dela, sem a sobra do corte.", "Area of each layer on the mold times its thickness and density, without cutting waste."),
    ("Zona", "Zone"),
    ("Região em que passam as mesmas camadas.", "Region crossed by the same layers."),
    ("Nenhuma camada passa por esta zona.", "No layer crosses this zone."),
    ("Rigidez da zona como se fosse um material só, para puxar no plano. X é o 0°.", "Stiffness of the zone as if it were a single material, for in-plane pull. X is 0°."),
    ("A pilha não é simétrica: a peça empena ao curar.", "The stack is not symmetric: the part warps when curing."),
    ("Falta o par de alguma camada inclinada: puxar a peça também a entorta.", "A slanted layer has no pair: pulling the part also skews it."),
    ("camadas seguidas no mesmo ângulo: a resina pode trincar entre elas. Intercale.", "layers in a row at the same angle: the resin may crack between them. Alternate them."),
    ("Menos de um décimo das camadas em 0°, 45°, −45° ou 90°: a peça fica fraca nessa direção.", "Less than a tenth of the layers at 0°, 45°, −45° or 90°: the part is weak in that direction."),
    ("Há material de exemplo nesta zona.", "This zone has an example material."),
    ("Matrizes A, B e D", "A, B and D matrices"),
    ("Força no plano para esticar.", "In-plane force to stretch."),
    ("Liga esticar com curvar. Zero na pilha simétrica.", "Links stretching and bending. Zero in a symmetric stack."),
    ("Momento para curvar.", "Moment to bend."),
    ("Conferir uma carga", "Check a load"),
    ("Carga por milímetro de largura, num trecho plano e longe de furos e bordas.", "Load per millimeter of width, on a flat stretch away from holes and edges."),
    ("Força no plano dividida pela largura. Exemplo: 1000 N numa tira de 25 mm são 40 N/mm.", "In-plane force divided by the width. Example: 1000 N on a 25 mm strip is 40 N/mm."),
    ("Momento dividido pela largura, em N·mm por mm. Exemplo: 500 N·mm numa tira de 25 mm são 20.", "Moment divided by the width, in N·mm per mm. Example: 500 N·mm on a 25 mm strip is 20."),
    ("A rigidez desta zona não permite a conta.", "The stiffness of this zone does not allow the calculation."),
    ("Do molde para fora.", "From the mold outwards."),
    ("Na direção da fibra, em MPa.", "Along the fiber, in MPa."),
    ("Atravessada à fibra, em MPa.", "Across the fiber, in MPa."),
    ("Cisalhamento no plano, em MPa.", "In-plane shear, in MPa."),
    ("σ1", "σ1"),
    ("σ2", "σ2"),
    ("τ12", "τ12"),
    ("FS TW", "SF TW"),
    ("FS máx", "SF max"),
    ("Quantas vezes a carga pode crescer pelo critério de Tsai-Wu.", "How many times the load can grow by the Tsai-Wu criterion."),
    ("Quantas vezes a carga pode crescer pelo critério da tensão máxima.", "How many times the load can grow by the maximum stress criterion."),
    ("Menor fator:", "Lowest factor:"),
    ("A primeira camada falha com esta carga.", "The first layer fails under this load."),
    ("Há camada sem resistência informada: sem as cinco, não há fator de segurança para ela.", "Some layer has no strengths entered: without all five there is no safety factor for it."),
    // ---- passo 5
    ("Página para imprimir", "Page to print"),
    ("Livro de camadas com a ordem, as zonas e a figura de cada corte. Abre em qualquer navegador.", "Layup book with the order, the zones and a picture of each cut pattern. Opens in any browser."),
    ("Tabela CSV", "CSV table"),
    ("A mesma ordem de laminação, para planilha.", "The same layup order, for a spreadsheet."),
    ("DXF de cada camada", "DXF of each layer"),
    ("Um arquivo por camada, em milímetros, com o corte plano, a direção da fibra e o ponto de começo.", "One file per layer, in millimeters, with the flat pattern, the fiber direction and the start point."),
    ("Atualizar sólido", "Update solid"),
    ("Gerar sólido", "Create solid"),
    ("Engrossa o molde com as camadas que cobrem ele inteiro. Os reforços locais não entram no sólido.", "Thickens the mold with the layers that cover all of it. Local reinforcements are not in the solid."),
    ("O sólido está com", "The solid has"),
    ("o laminado, com", "the laminate has"),
    ("O sólido não leva os reforços locais; a massa e as zonas acima levam.", "The solid leaves out local reinforcements; the mass and the zones above include them."),
    ("Grava a página para imprimir, com a ordem de laminação e os cortes.", "Saves the page to print, with the layup order and the cut patterns."),
    ("livro de camadas", "layup book"),
    ("Pasta para os DXF das camadas", "Folder for the layer DXF files"),
    ("Sem corte plano", "No flat pattern"),
    ("Nenhuma camada cobre o molde inteiro: não há o que engrossar.", "No layer covers the whole mold: there is nothing to thicken."),
    ("O sólido sai de uma superfície só. Junte as superfícies do molde e use a junção.", "The solid comes from a single surface. Join the mold surfaces and use the join."),
    ("Estimativa para orientar o projeto. Não substitui a análise, os ensaios e a responsabilidade de um engenheiro.", "Estimate to guide the design. It does not replace the analysis, tests and responsibility of an engineer."),
    ("A rigidez vale para laminado fino e plano. O giro da fibra é só geometria: não vê atrito nem prensa, e na camada unidirecional é uma primeira ideia.", "The stiffness holds for a thin, flat laminate. The fiber turn is geometry only: it ignores friction and press, and for a unidirectional layer it is a first idea."),
    // ---- livro
    ("vez(es)", "time(s)"),
    ("Ordem", "Order"),
    ("Espessura (mm)", "Thickness (mm)"),
    ("Área no molde (cm²)", "Area on mold (cm²)"),
    ("Área cortada (cm²)", "Cut area (cm²)"),
    ("Massa (g)", "Mass (g)"),
    ("Cisalhamento (°)", "Shear (°)"),
    ("Sequência", "Sequence"),
    ("área do molde", "mold area"),
    ("Zonas", "Zones"),
    ("Área (cm²)", "Area (cm²)"),
    ("Ordem de laminação", "Layup order"),
    ("A camada 1 é a que encosta no molde.", "Layer 1 is the one touching the mold."),
    ("Moldes planos", "Flat patterns"),
    ("A seta é a direção da fibra. A cruz é o ponto que encosta primeiro. As figuras mostram a face que não encosta no molde. Corte pelo DXF, que está em escala.", "The arrow is the fiber direction. The cross is the point that touches first. The figures show the face away from the mold. Cut from the DXF, which is to scale."),
    ("face que não encosta no molde", "face away from the mold"),
    // ---- curso e mapa
    ("Escolher o molde", "Choose the mold"),
    ("A primeira camada encosta no molde, e todo ângulo é contado a partir do 0°.", "The first layer touches the mold, and every angle is counted from 0°."),
    ("Abra o painel do laminado e ache no 3D a seta do 0°.", "Open the laminate panel and find the 0° arrow in 3D."),
    ("Montar as camadas", "Build the layers"),
    ("Cada camada resiste mais na direção da fibra; por isso se misturam ângulos.", "Each layer is stronger along its fibers; that is why angles are mixed."),
    ("Acrescente uma camada e troque o ângulo dela para 45°.", "Add a layer and change its angle to 45°."),
    ("Conferir o laminado", "Check the laminate"),
    ("O corte mostra onde o reforço começa; as fibras mostram se a camada assenta.", "The section shows where the reinforcement starts; the fibers show whether the layer lies down."),
    ("Veja o corte: no reforço a pilha fica mais alta.", "See the section: the stack is taller at the reinforcement."),
    ("Veja as fibras da camada escolhida na lista.", "See the fibers of the layer selected in the list."),
    ("Levar para a oficina", "Take it to the shop"),
    ("O livro de camadas diz a ordem e o tamanho de cada corte.", "The layup book gives the order and the size of each cut pattern."),
    ("Grave o livro de camadas e abra no navegador.", "Save the layup book and open it in the browser."),
    ("Gere o sólido para usar o painel numa montagem.", "Create the solid to use the panel in an assembly."),
    ("Molde, camadas, conferência e livro de camadas.", "Mold, layers, checking and layup book."),
    ("Da superfície do molde ao livro de camadas, com o corte de cada uma.", "From the mold surface to the layup book, with the cut pattern of each layer."),
    ("Escolher a superfície do molde e a direção de 0°.", "Choose the mold surface and the 0° direction."),
    ("Montar a lista de camadas e o contorno dos reforços.", "Build the layer list and the reinforcement outlines."),
    ("Ver o corte, as fibras e onde a camada pode enrugar.", "See the section, the fibers and where the layer may wrinkle."),
    ("Gravar o livro de camadas e o DXF, e gerar o sólido.", "Save the layup book and the DXF, and create the solid."),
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

    /// Todo texto fixo da bancada tem inglês: os do painel, os avisos e os do livro.
    #[test]
    fn textos_da_bancada_tem_traducao() {
        let sem_teste = |f: &'static str| f.split("#[cfg(test)]").next().unwrap();
        let fontes = [sem_teste(include_str!("compositos_ui.rs")), sem_teste(include_str!("compositos.rs")), sem_teste(include_str!("../../fenkra-laminado/src/livro.rs"))];
        let mut faltam = vec![];
        for f in fontes {
            for abre in ["tr(\"", " t(\"", "com(n, \"", "passo(ui, 1, \"", "passo(ui, 2, \"", "passo(ui, 3, \"", "passo(ui, 4, \"", "passo(ui, 5, \"", "::Unidirecional, \"", "::Tecido, \"", "::Nucleo, \"", "\", \"", "(1, \"", "(2, \"", "(3, \"", "(4, \"", "(5, \"", "0.005, \"", "0.01, \"", "500., \"", "50., \"", "1., \""] {
                for t in f.split(abre).skip(1).filter_map(|x| x.split('"').next()) {
                    // identificador, unidade e símbolo não são texto
                    let texto = t.contains(' ') && t.trim() == t && t.chars().filter(|c| c.is_alphabetic()).count() > 3;
                    if texto && !t.contains(['{', '<', '=', '\\']) && !t.contains("num_") && !crate::i18n::tem_traducao(t) {
                        faltam.push(t.to_string());
                    }
                }
            }
        }
        for m in fenkra_laminado::FABRICA {
            assert!(crate::i18n::tem_traducao(m.0), "{}", m.0);
        }
        for t in ["Camadas", "Camada", "Material", "Contorno", "Zona", "Resultado", "Saída", "Massa", "massa", "camadas", "espessura", "Separadas", "Corte", "Núcleo", "Tirar", "Duplicar", "Distância", "Ângulo (°)", "Densidade", "Outro lado", "Giro", "Superfícies", "No 3D", "Centro", "Reforço local", "Gravado"] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
        faltam.sort();
        faltam.dedup();
        assert!(faltam.is_empty(), "sem tradução: {faltam:#?}");
    }
}
