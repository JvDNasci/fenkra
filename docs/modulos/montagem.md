# Montagem

**Português** · [English](montagem.en.md)

Estado do módulo no Fenkra (alpha.26). Comparação com outros CADs em [benchmark/montagem.md](../benchmark/montagem.md).

## ✅ Pronto

- **Inserir componente e fixar** (Inserir, fixar) — `asm_inserir.rs`, `insercao.rs`: painel com miniaturas, peça no cursor, uma cópia por clique, primeira fixa na origem (B262); AsmFix, modos editável/visualização.
- **Restrições padrão** (Restrições) — MateCmd: Coincident, Contact, Distance, Angle, Parallel, Perpendicular, Auto, AlignOnce. Distância e Ângulo nascem com a medida atual; Inverter alinhamento e Inverter lado separados (B71).
- **Pontos de encaixe** (Restrições e juntas) — `encaixe.rs`, `asm_encaixe.rs`: candidatos da face sob o cursor com sistema de eixos, tecla L trava, giro de 90°, Inverter e deslocamento com fórmula (B99).
- **Prévia e confirmar** (Restrições e juntas) — `proposta::Comando` resolve numa cópia; fantasma na posição final, Enter aceita, Tab inverte, Esc cancela (B244, ADR 0018).
- **Diagnóstico de conflito** (Restrições e juntas) — `conflito.rs`: sem solução, a prévia fica vermelha e aponta o menor conjunto de restrições em conflito, no painel, na árvore e no 3D; o painel mostra os GDL antes e depois (B103, ADR 0046).
- **Solver por aglomerados** (Restrições e juntas) — `solve.rs`: a montagem se divide em grupos independentes, e o que já está travado entre si vira um corpo só antes da conta (B103, ADR 0046).
- **Símbolos no modelo** (Restrições e juntas) — `simbolos.rs`, `asm_simbolos.rs`: ancorados na geometria, cota e arco arrastáveis, ocultar por tipo, grade para montagens grandes (B245).
- **Origem da montagem** (Árvore) — `ORIGEM`, planos, eixos e ponto usados como referência (B22, ADR 0018).
- **Manipulador** (Mover e girar) — `manipulador.rs`, `solve::liberdade`: referência, pivô, passo, colisão com escopo, alças só do que as restrições deixam, valor digitado (B261).
- **Subconjunto da seleção** (Subconjunto) — extract_subassembly leva o que é de dentro, religa ao nó o que liga com o exterior e relata o resto; inserir_de_volta desfaz sem perda (B73).
- **Referências vivas** — `releitura.rs`: face pelo ponto clicado, aresta e vértice pela malha, ponto de encaixe pelo tipo e geometria da montagem pela identidade. Vale para restrição, junta e repetição (B99, B263, B55).
- **Restrição rápida / inteligente** (Restrição rápida) — quick_options, after_view_quick.
- **Juntas cinemáticas** (Juntas) — AsmJoint, kin.rs; comandos; tipo automático, modos de origem, alinhamento e Animar na criação (B260).
- **Limites de junta** (Juntas) — `kin.rs`, `asm_limites.rs`: Mínimo, Atual e Máximo por grau de liberdade, caixa por extremo que guarda o valor, marca na árvore, arco, trilho e a própria trajetória arrastáveis no 3D. O solucionador impõe a faixa: comando e arraste param no batente, sem contar como falha (B36).
- **Estudo de movimento** (Simular) — `estudo.rs`, `asm_estudo.rs`: painel na coluna da esquerda com cursor direto por grau de cada junta (pelo solucionador, sem quadros), leis em `t` e quadros só para tocar, cursor de tempo, gráficos com eixos e unidades, trajetória de um ponto no 3D e lista do que falta comandar, presa a cada junta e calculada por teste de posto (B121).
- **Peso e forças** (Simular › Peso e forças): `dinamica.rs`, `asm_dinamica.rs`: movimento com a massa das peças, torque ou força por junta, atrito, batente e contato entre pares; gráficos de reação, posição e esforço do motor; `simular_mecanismo` na API e na conexão com IA, com o esforço que segura parado (B673, ADR 0166).
- **Tensão no mecanismo** (seção "Tensão na peça" do estudo de movimento; `tensao_no_mecanismo` na CLI e no MCP): `tensao.rs`, `asm_tensao.rs` do app, `mecanismo.rs` da CLI: calcula a tensão de uma peça no pior instante do movimento, em cada batida e no fim de curso, com as forças das juntas e a inércia; avisa quando a malha é grossa para a parede. Decisão no [ADR 0170](../arquitetura/adr/0170-tensao-a-partir-do-mecanismo.md).
- **Mecanismo de barras** (Juntas › Mecanismo de barras): `barras4.rs`, `barras4_pecas.rs`, `asm_barras4.rs`: a pessoa diz o curso da saída e o programa sorteia proporções, mostra a estatística e as melhores, move a escolhida no 3D e cria as peças com olhais, pinos e juntas; plano, com eixos cruzados ou de cinco barras com dois motores; `quatro_barras` na API e na conexão com IA, com relatório em HTML (B674, ADR 0171).
- **Pessoa que usa o projeto** (Ergonomia): `ergonomia/roteiro.rs`, `apoio.rs`, `pecas.rs`, `conferir.rs`, `relatorio_pessoa.rs`, `ergonomia_ui.rs`: um roteiro de ações (andar, subir, abrir a porta, apoiar, agachar, ajoelhar, descer) vira movimento com o pé e a mão presos no lugar; a porta anda no mesmo cursor de tempo; confere choque, folga, alcance, equilíbrio, RULA e REBA em três corpos; quadros em PNG para vídeo; `simular_pessoa` na API e na conexão com IA, com página em HTML (B676, ADR 0169).
- **Posições nomeadas** (Simular › Posições) — `posicoes.rs`, `asm_posicoes.rs`: valores de juntas e cotas com tempo de transição, ordem, atualizar e reordenar; tocar e cursor pelo percurso; exportar `animacao.csv` e uma imagem por quadro da área 3D (B123).
- **Acoplamentos mecânicos** (Engrenagem, cremalheira, polia, came) — MateKind Gear/RackPinion; couplings; teste came_e_seguidor.
- **Graus de liberdade** (GDL na árvore) — dof_per_comp; selos na árvore.
- **Padrão de componentes** (Repetição) — `repeticao.rs`, `asm_repeticao.rs`: direção por aresta, eixo ou face, Pelos furos, vários componentes, segunda direção, fantasmas, seta e marcas para pular (B263).
- **Interferência e colisão** (Interferência) — `interferencia.rs`, `asm_interf.rs`: painel próprio, escopo, coincidência, subconjunto como peça única, realce do volume comum, ignorados salvos na montagem (B264); colisão ao arrastar.
- **Folga e envelope** (Juntas): `varrido.rs`, `asm_varrido.rs`: percorre uma junta e mostra a menor folga por posição num gráfico clicável; une as posições numa malha leve guardada na montagem, com aviso de desatualizada e gravação em STL (B122, ADR 0141).
- **Grandes montagens** — `lod.rs`, `view.rs::compor`, `instancias.rs`, `asm_fundo.rs`: cópias dividem a malha na placa de vídeo, até três níveis de detalhe escolhidos pelo erro na tela, composição fora da thread da interface e versão simplificada por componente (B125, ADR 0053).
- **Vista explodida** (Exibição) — `display.rs`, `asm_exibicao.rs`: painel com Estados, Explosão e Animação; lista de passos reordenável (linear, radial, espaçamento automático, suprimível), a seta do manipulador cria o passo, linhas pontilhadas automáticas que seguem para o desenho, quadros-chave arrastáveis (B286).
- **Conjunto de fixadores** (Fixadores) — `conjuntos.rs`, `asm_conjunto.rs`: comando na árvore que manda em várias pilhas, com pilhas livres sob a cabeça e na contracabeça, alvos por furo, ponto ou vetor, regras de diâmetro por cor e cerca na vista (B375, ADR 0078).
- **Resistência dos prendedores** (Fixadores › Conjunto de fixadores › Resistência): `prendedores.rs`, `prendedores_conta.rs`, `asm_prendedores.rs`: a força em cada parafuso ou rebite sai do equilíbrio da montagem (peso, carga de fora, movimento, pancada); diâmetro, classe, espessura, furo e borda são lidos do modelo; tração, corte, os dois juntos, esmagamento, rasgo e escorregamento com a conta e a fonte, cor por estado no 3D e o menor tamanho que passa. Trocar o parafuso refaz a conta; dado que falta sai como não verificado. `criar_prendedores` e `verificar_prendedores` na API e na conexão com IA (B678, ADR 0172).
- **Fileira de prendedores** (Fixadores): `fileiras.rs`, `asm_fileira.rs`: rebites, pinos com colar ou parafusos ao longo de uma borda ou curva, em face plana ou curva, com eixo na normal, furo nas peças atravessadas, comprimento pela espessura, linhas alternadas e pular um só. Família, tamanho, comprimento e pilha se trocam no Assistente de prendedores (B621, ADR 0122). Estágio piloto ou final por peça, borda oposta, outras guias, estações em nervuras, edição por grupo e conferência de colisão e ferramenta: `fileira_estacoes.rs`, `fileira_confere.rs` e `asm_fileira_extra.rs` (ADR 0151).
- **Tangente e largura** (Restrições): `tangencia.rs`: cilindro encostado num plano ou noutro cilindro, com o raio relido da peça; item no meio de duas faces, que continua no centro quando a largura muda (B615).
- **Espelhar componente** (Inserir): `espelho.rs`, `asm_espelho.rs`: cópia do outro lado de uma face ou plano, com o mesmo arquivo se a peça tem simetria ou com a peça oposta ligada à original (B615, ADR 0131).
- **Restrição rápida** (Restrições): `asm_cmd.rs`: dois cliques gravam a restrição com o tipo do par; no conflito o painel fica aberto (B497).
- **Reusar padrão** (Inserir): `reuso.rs`, `asm_reuso.rs`: o componente preso a um furo é montado nos outros furos do padrão, com as restrições relidas em cada um (B497).
- **Graus livres** (menu do componente): `graus.rs`, `asm_graus.rs`: giros e deslizes que sobram, com o eixo, e a restrição que tira cada um (B498).
- **Numerar pela ordem da árvore** (Lista de peças): `bom.rs` (`itens_pela_arvore`): o item é a posição na árvore, na lista e nos balões; os números fixos ficam guardados (B498).
- **Atualização sob pedido** (Restrições): `solve.rs::conferir`: nada anda até o Atualizar; pendentes marcadas na árvore; gravada na montagem (B497).
- **Lista de materiais (BOM)** (BOM) — AsmBom; numeração de itens.

## 🟡 Parcial

- **Peça no contexto e links** (Peça no contexto, copiar geometria) — AsmNewPart, AsmLink; links com estado, política por link, transformação viva e grafo acíclico em `links.rs` (B70, ADR 0013); peças não 100% editáveis vendo as outras (DR-31). `DR-31`
- **Recursos de montagem** (Recorte pela peça, furo entre peças) — AsmFeat(0/1) corta só a forma exibida na montagem: não grava furo nas peças, não entra no hole_table nem nos Fixadores; posição só pelo clique, Ø padrão 6. `B57`
- **Seleção e edição na árvore** (Árvore da montagem) — Ctrl, Shift e Alt; ocultar, apagar e isolar valem para a seleção (B22). `DR-32`
- **Fixadores automáticos** (Fixadores, Assistente de prendedores) — preencher_furos: pilha parafuso/arruela/porca com restrições (B29) e trava de giro, 0 GDL por padrão (B62); `pilhas.rs`, `asm_fixadores.rs`: pilha recalculável ligada ao furo, tabela, ponto manual e diagnóstico por ponto (B98, ADR 0034). `B51`
- **Publicações e referências na montagem** (Geometria da montagem) — `geometria.rs`, `publicacoes.rs`, `releitura.rs`: sketch, ponto, eixo e plano no sistema da montagem, peça esqueleto e publicações. Restrição e junta se prendem direto nessa geometria e a seguem quando ela muda. `B55`
- **Editar peça no contexto** (Editar peça (troca de bancada)) — edit_part troca para a bancada Sólidos; outras peças só como arestas; Voltar salva sempre; links sem estado. `B54`

## ❌ Ainda não existe

- **Restrições avançadas** (—) — Sem largura, simetria ou caminho; o limite existe nas juntas, não em Distância e Ângulo. `BM-MON-01`
- **Conexão parafusada** (—) — Fixadores só preenchem furos já existentes. `B58`
