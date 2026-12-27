# Desenvolvimento

**Português** · [English](desenvolvimento.en.md)

Como compilar, testar, gerar release e versionar o Fenkra (Rust + OpenCASCADE 8.0.1).
O que já existe em cada módulo está no [checklist](requisitos/checklist.md) e nos arquivos de [módulos](modulos/).

## Como compilar e rodar (Windows)

Pré-requisitos (uma vez):

1. Visual Studio com o workload **Desenvolvimento para desktop com C++** (MSVC).
2. Rust (rustup, toolchain `stable-x86_64-pc-windows-msvc`).
3. OpenCASCADE via vcpkg em `C:\dev\vcpkg`:

```bash
git clone https://github.com/microsoft/vcpkg.git C:/dev/vcpkg
```

```bash
C:/dev/vcpkg/bootstrap-vcpkg.bat -disableMetrics
```

```bash
C:/dev/vcpkg/vcpkg.exe install opencascade:x64-windows-release
```

Outro local: defina a variável `OCCT_ROOT` apontando para a pasta `installed/<triplet>`.

4. openNURBS, para ler e gravar 3DM (B211, ADR 0090). O fonte não fica no repositório; baixe a versão
   fixada uma vez, na raiz do repositório:

```bash
python -I scripts/baixar_opennurbs.py
```

O script clona o repositório oficial no commit fixado e guarda só os fontes da biblioteca em
`third_party/opennurbs` (fora do git). O `build.rs` do `fenkra-3dm` procura em `FENKRA_OPENNURBS` e depois
em `third_party/opennurbs` desta pasta ou de qualquer pasta acima, então os worktrees de
`.claude/worktrees` usam a cópia da raiz. A primeira compilação leva uns 4 minutos com 2 tarefas; depois,
mudar só a ponte não recompila o openNURBS. Sem o fonte, o Fenkra compila sem 3DM e a importação de um
3DM responde como obter o openNURBS.

Rodar:

```bash
cargo run -p fenkra-app --release
```

Testes:

```bash
cargo test --workspace
```

## Testes

- Os testes são `#[test]` dentro de cada crate (ex.: `tests_aba_curva` em `crates/fenkra-solidos/src/lib.rs`).
  O padrão é montar o documento em código, recalcular e conferir **status Ok, volume, caixa envolvente**
  e, na chapa, o estado **dobrado e planificado**.
- Rodar um grupo: `cargo test -p fenkra-solidos aba_`.
- A tela inicial tem exemplos que também são testados (`exemplos_recalculam_sem_erro`).

## Automação sem interface

`fenkra-cli` roda comandos de peça com saída JSON, e `fenkra-mcp` é o servidor local para agentes. O contrato está em
[formatos/api-json.md](formatos/api-json.md), e o guia do servidor, em [automacao/mcp.md](automacao/mcp.md).

```bash
cargo test -p fenkra-cli -p fenkra-mcp
```

O teste da API Python roda junto, se houver `python` no `PATH`.

## Abrir um arquivo pela linha de comando

`fenkra-app <arquivo>` abre um `.fkp` (peça), `.fka` (montagem) ou `.fkd` (desenho) ao iniciar, e é o
que o sistema entrega no duplo clique quando a extensão está associada ao programa. A peça abre na
bancada do conteúdo (chapa, estrutural, forma livre, superfícies ou sólidos). Opções como `--seguro`
podem vir junto; o `.fkv` tem caminho próprio (`--abrir-fkv`).

## Variáveis de ambiente para testar o app

Qualquer variável `FENKRA_DEMO*` (e `FENKRA_ABRIR`, `FENKRA_BANCADA`) faz o app **não gravar** as
preferências do usuário.

| Variável | Efeito |
|---|---|
| `FENKRA_DEMO_EXEMPLO=n` | abre o exemplo n (0–6) da tela inicial |
| `FENKRA_DEMO_CAMERA=yaw,pitch,fator` | gira a câmera no primeiro enquadramento (graus, graus, distância × enquadrada) — capturas reproduzíveis |
| `FENKRA_DEMO_LEVE=1` | mostra a caixa de sugestão do modo leve (motivos de exemplo) |
| `FENKRA_DEMO_RELATORIO=1` | mostra um relatório de falha de exemplo, sem gravar nada |
| `FENKRA_DEMO_INICIO=1` | mostra a tela inicial |
| `FENKRA_DEMO_ANIMAR=1` | anima a tela inicial mesmo com os efeitos de animação do Windows desligados (B455) |
| `FENKRA_DEMO_TEMA=<nome>` | usa o tema (Escuro, Claro, NeoTech Minimalista…) |
| `FENKRA_DEMO_IMPORTAR=<arquivo>` | abre o painel de importação com o arquivo; `FENKRA_DEMO_IMPORTAR_OK=1` confirma sozinho |
| `FENKRA_DEMO_INVALIDO=1` | todo corpo conta como inválido na conferência de validade (B413): a árvore mostra o aviso "sólido inválido" em cada comando que mexe em corpo |
| `FENKRA_DEMO_DEFEITO=n` | com a confirmação automática, já realça o defeito n do relatório |
| `FENKRA_DEMO_PASTA=<pasta>` | grava as peças de um conjunto importado nessa pasta, sem perguntar; a peça sem arquivo também salva nela, sem abrir o diálogo |
| `FENKRA_DEMO_ABRIR=<caso>` | com `FENKRA_DEMO_ASM=1`, percorre a ida e a volta entre a montagem e a peça ativa, um passo a cada cálculo assentado: `ida` (peça ativa com o conjunto em volta), `volta`, `suja` (a pergunta ao voltar), `editada` (edita, salva e volta) e `ausente` (o arquivo da peça sumiu) |
| `FENKRA_DEMO_ASM=inserir_mouse` | só o painel Inserir peça, sem cursor fixo, com uma peça `barrada` (comando em erro) na pasta; os cliques vêm de `FENKRA_DEMO_PAINEL`, pelo caminho do mouse de verdade |
| `FENKRA_DEMO_ASM=inserir_fora` | aviso "Peça de fora do projeto" (B445): projeto com uma `placa.fkp` e a mesma peça vinda de uma pasta externa, com o nome que vai mudar para `placa_2.fkp` |
| `FENKRA_DEMO_EXPORTAR=iges` | abre o painel de exportação (`iges` ou outro valor para STEP) |
| `FENKRA_DEMO_EXPORTAR_PMI=grafico` | com `FENKRA_DEMO_EXPORTAR`, abre em STEP AP242 com o modo de PMI (`nenhum`, `grafico` ou `ambos`) |
| `FENKRA_DEMO_VISUALIZACAO=1` | abre o painel Exportar visualização (B365); `FENKRA_DEMO_VISUALIZACAO_ARQUIVO=<arquivo>` grava ao clicar em Exportar sem abrir o diálogo; `FENKRA_DEMO_VISUALIZACAO_RA=1` abre na realidade aumentada (B184), e aí o arquivo é a pasta |
| `FENKRA_DEMO_DEFORMACAO=1` | liga "Mostrar deformação" (B579): a aba de linha de dobra curva vem pintada pela deformação da borda livre e a legenda abre; use com `FENKRA_ABRIR=<arquivo>` (ex.: `docs/pesquisa/asa/nervura.fkp`) |
| `FENKRA_DEMO_CHAPA`, `_EST`, `_SUP`, `_ASM`, `_PMI`, `_DWG` | abre o exemplo de cada bancada |
| `FENKRA_DEMO_ASM=<nome>` | montagem de exemplo com: `mec` (mecanismo), `cmd` (restrição com fantasma), `junta` (junta automática), `simbolos` (cota e junta no modelo), `manip` (manipulador numa dobradiça), `limites` (arco e trilho de uma junta escolhida), `limites_cmd` (limites na criação da junta), `conflito` (proposta sem solução, com a restrição apontada), `exibicao`, `explosao` e `explosao_anim` (painel de exibição em cada aba), `duzentas` (200 restrições), `inserir` e `inserir_vazia` (peça no cursor), `interf`, `interf_oculta` e `interf_transparente` (realce da interferência), `repeticao` (fantasmas e marcas), `fixadores` (assistente), `conjunto` (caixa do conjunto com pilha de cinco itens, alvos por furo, ponto e vetor), `conjunto_regras` (com o cadastro de regras por cor), `conjunto_cerca` (cerca desenhada sobre os furos e pontos), `encaixe` (pontos de encaixe), `grade<N>` (N peças iguais), `bom_config` (lista de peças com o PN de cada configuração e o erro de uma inexistente), `subproduto` (B439: subproduto com a peça Tampa ao lado das placas, gravado no `conjunto.fka` para o teste de mouse abrir pela linha de comando) |
| `FENKRA_DEMO_ESTUDO=<caso>` | com `FENKRA_DEMO_ASM=mec`, estudo de movimento na coluna (B121, B123): `falta` (giro sem comando marcado no 3D), `forcas` (o mecanismo solto com o peso das peças e os gráficos de reação), `tensao` (o mesmo, e depois a tensão na peça que se move), `posicoes` (três posições gravadas, percurso tocado e parado no meio, com trajetória e gráficos), `exportar` (o mesmo, exportando para `FENKRA_DEMO_EXPORTAR_ANIMACAO=<pasta>`, que recebe `animacao.csv`, `quadro_NNNN.png` e `pronto.txt`) |
| `FENKRA_DEMO_ASM=grade<N>` / `variado<N>` / `inserir_limite` | N peças iguais; N peças diferentes (nenhuma divide malha); peça na mão com teto de triângulos baixo, para ver a oferta da versão simplificada |
| `FENKRA_DEMO_ASM=perdida` | restrição cuja face sumiu da peça, já selecionada: ⚠ na árvore, selo PERDIDA e o botão Reancorar |
| `FENKRA_MEDIR_QUADROS=<arquivo.csv>` | grava o tempo de CPU de cada quadro, as fases pesadas e os bytes na placa (B125, B259) |
| `FENKRA_MEDIR_QUADROS=<arquivo.csv>` (B347) | além do acima, grava o intervalo entre quadros (`intervalo_ms`), o total da interface (`ui_total_ms`) e cada etapa do quadro (`etapa_<nome>_ms`: `pre_*`, `top`, `paineis`, `viewport`, `vp_*`, `cena`...); a etapa que passar de 2 ou 3 ms num app parado é a suspeita |
| `FENKRA_SEM_CACHE_FORMAS=1` / `FENKRA_CACHE_FORMAS=<pasta>` | (B393, ADR 0085) desliga as formas das peças e as linhas das vistas de montagem guardadas em disco (`%LOCALAPPDATA%\Fenkra\formas`), ou troca a pasta delas |
| `FENKRA_MEDIR_QUADROS=<arquivo.csv>` (B259) | além do acima, cada passada da interface grava `parede` (ms), `cpu_thread` (ms que a thread da interface rodou nela) e `ocioso_sistema` (fração ociosa da máquina); `python -I scripts/benchmark/quadros_longos.py <arquivo.csv> [limite_ms]` lista os quadros acima do limite e diz se a causa foi o programa, o sistema ocupado ou espera (ver `docs/pesquisa/quadros-longos-do-kart.md`) |
| `FENKRA_DEMO_GIRAR=<graus por quadro>` | gira a câmera sozinha a cada quadro, como um arrasto contínuo, para medir o quadro em movimento (use com `FENKRA_MEDIR_QUADROS`) |
| `FENKRA_MEDIR_FIM=<n>` | fecha o programa depois de n quadros |
| `FENKRA_MEDIR_GPU=1` | com `FENKRA_MEDIR_QUADROS`, espera a placa depois da viewport e grava `gpu_vp_ms` (tira o paralelismo entre CPU e placa, então o tempo de quadro medido sobe) |
| `FENKRA_DEMO_EFEITOS=desligados\|rapido\|equilibrado\|alto\|sem_pbr` | (B139) força os efeitos da vista (sombra suave, oclusão, PBR) para capturas e medidas de antes e depois |
| `FENKRA_DEMO_CENA=chao\|reflexo\|luz\|cores\|panoramica\|camera` | (B182) abre o painel da cena com uma cena de exemplo: chão, chão com reflexo, luz fixa colorida, aparências de corpo e face, imagem panorâmica gerada, ou câmera guardada e restaurada depois de girar a vista |
| `FENKRA_DEMO_ABA=<n>` | abre o painel de comando já na aba n (a primeira é 0), para capturas sem mouse |
| `FENKRA_DEMO_DOBRA=1` | tubo retangular dobrado em U na bancada Estrutural; com `FENKRA_EDITAR=Membro` abre o painel do nó de dobra |
| `FENKRA_DEMO_FORMA=<modo>` | abre uma cúpula em edição na bancada Forma livre; `gaiola`, `liso`, `laco`, `tangencia`, `suave` (círculo de influência), `selecao` (laço selecionado) `vinculos` (nós presos e cota) e `perdido` (o pai apagado) já mudam o que aparece; `converter`, `g0` e `g2` abrem o relatório da conversão; `anel` abre a primitiva Anel |
| `FENKRA_DEMO_DOBRA=1` | tubo retangular dobrado em U na bancada Estrutural; com `FENKRA_EDITAR=Membro` abre o painel do nó de dobra. Com `canto`, `v` ou `multiplo` no lugar do 1, as duas dobras usam V com raio, V comum ou V múltiplo (tubo fechado no 3D) |
| `FENKRA_DEMO_FOLGA=<dobra>,<solda>` | (B442) com `FENKRA_DEMO_DOBRA=v`, `multiplo` ou `canto`, preenche a folga de dobra e a folga de solda das duas dobras, em mm (por exemplo `2,1`) |
| `FENKRA_DEMO_ASM=<nome>` | montagem de exemplo com: `mec` (mecanismo), `cmd` (restrição com fantasma), `junta` (junta automática), `simbolos` (cota e junta no modelo), `manip` (manipulador numa dobradiça), `duzentas` (200 restrições) |
| `FENKRA_DEMO_MALHA=<modo>` | acrescenta um corpo de malha ondulado à peça e abre o comando: `importar`, `reparar` (calota aberta), `decimar`, `booleana`; `solido` e `facetado` (B169) trazem a malha de uma placa com furo e arestas arredondadas e abrem Malha para sólido no modo de primitivas ou facetado |
| `FENKRA_DEMO_IMPRESSAO=1` | abre o preparo de impressão com a peça aberta; no lugar do 1, `analise` (limites altos, para o mapa aparecer), `compensar`, `dividir`, `miolo` ou `vigas` aplicam a receita sozinhos; `FENKRA_DEMO_IMPRESSAO_ARQUIVO=<arquivo>` grava o 3MF sem perguntar |
| `FENKRA_EXIBIR=inclinacao\|isofotas\|dfm` | abre já no modo de análise (além de `zebra` e `curvatura`); com `dfm`, `FENKRA_DEMO_DFM=<parte do nome do perfil>` escolhe o processo (`fresagem`, `chapa`, `inje`, `3d`), liga o mapa de espessura e varre sozinho |
| `FENKRA_DEMO_ANALISE=<lista>` | (B180) ajusta as análises de superfície, itens separados por vírgula: `corte:<eixo 0-2>:<posição 0-1>` liga o plano de corte com o porco-espinho, `inverte`, `sem_pente`, `faixas:<n>`, `eixo:<n>` e `reflexo` (zebra), `linhas:<n>` e `luz:<0-3>` (isofotas), `curv:max\|media\|gauss\|min` (mapa de curvatura) |
| `FENKRA_DEMO_SAIDA=faixa\|classe\|particao` | (B197, B129: `particao` liga também a linha e a superfície de partição) com `FENKRA_EXIBIR=inclinacao`, pinta cada face pela faixa do pior ângulo de saída ou pela classe (cavidade, núcleo, lateral, ambígua), com o undercut em erro e a contagem no painel |
| `FENKRA_DEMO_PLASTICO=1\|avancado\|aviso` | (B198) põe a primeira regra plástica de fábrica na peça e abre o painel Regra plástica; `avancado` liga o modo avançado; `aviso` baixa a parede máxima para 2,2 mm (com `FENKRA_DEMO_EXEMPLO=2`, a casca de 2,5 mm avisa na árvore) |
| `FENKRA_DEMO_DWG=1` com `_ALCA`, `_DIALOGO`, `_CENTROS`, `_TABELA`, `_SIMBOLO`, `_ESBOCO`, `_INSPECAO`, `_AUTO` | desenho de exemplo já no estado a capturar: `_ALCA=corte\|detalhe\|projetada\|arrastando` (vista selecionada com alças; `arrastando` finge o arraste da vista de topo, com linha de alinhamento e cota ao vizinho), `_DIALOGO=novo\|exportar\|cota`, `_CENTROS=simples\|linear\|circular\|todos`, `_TABELA=1` (sem a coluna Rosca, com etiquetas e a linha A2 em destaque), `_SIMBOLO=rug\|solda`, `_ESBOCO=colocar\|vista\|folha` (B352: comando armado, ou esboço de exemplo em edição preso à primeira vista ou solto na folha), `_INSPECAO=1|medido|pmi` (B117: balões de inspeção ligados e a tabela de características na folha; `medido` com duas medições, uma fora; `pmi`, com `FENKRA_DEMO_DWG=importar`, importa o PMI da placa e mostra o número do 3D na folha), `_AUTO=1` (B144: esvazia o exemplo e roda o desenho automático numa folha nova), `_BALOES=1|auto` (B149: balões dividido, com quantidade, nós e formas, meia cota, cota de arco e rugosidade em várias linhas; `auto` arma o comando Balões automáticos) |
| `FENKRA_DEMO_DWG=conjunto` / `setas` | (B412) o conjunto de vistas em escala 2:1 numa folha A1, sem as vistas se cobrirem; (B370) nota com três setas, uma presa ao modelo, selecionada para mostrar as alças (círculo na ponta, quadrado no início). Com `FENKRA_DEMO_ARQUIVO=<.fkd>` o desenho do kart mostra a projeção de montagem em segundo plano, com a barra de progresso e o botão Cancelar (B427) |
| `FENKRA_DEMO_DWG=carimbo` / `carimbo_ligado` / `carimbo_tabelas` / `camadas` / `destaque` | (B602) conferência do carimbo importado de um DXF montado no código, com as sugestões ligadas e com tabelas prontas; (B607) gerenciador de camadas e conjunto de cinco placas com a do meio em destaque |
| `FENKRA_DEMO_FOLHA2D=<arquivo>` / `1` | (B211) abre um DXF, DWG ou SVG como desenho, como o Abrir do desenho técnico; com `1`, grava antes um DXF de prova (contorno, furo de centro, arco oculto, eixo fino e texto numa A3) e abre esse |
| `FENKRA_DEMO_EXTERNOS=1` | (B211) abre as configurações na página Programas externos, com a pasta do LibreDWG e se `dwg2dxf` e `dxf2dwg` foram achados |
| `FENKRA_DEMO_JANELA=ocultar_pasta\|ocultar_corpo\|ponto_referencial` | (B16, B24) sketches do primeiro corpo numa pasta de comandos oculta; o primeiro corpo oculto (os sketches dele somem junto); ponto no plano YZ selecionado, com as setas do referencial |
| `FENKRA_DEMO_JANELA=controle_visual\|menu_janela\|opcoes_mouse` | (B440) o controle visual (projeção, estilo, esconder e mostrar, ambiente de ocultos) ou o menu Janela numa janela fixa; `opcoes_mouse` abre as configurações na navegação com a tabela do perfil, escolhido por `FENKRA_DEMO_NAV=<nome gravado>` (ex. `MeioGira`) |
| `FENKRA_DEMO_JANELA=nova_pasta` | (B24) dois pontos novos agrupados por "Selecionados → nova pasta" dentro da pasta de geometria que já existe (use com `FENKRA_DEMO_EXEMPLO=0`) |
| `FENKRA_DEMO_JANELA=filete_regra` | (B95) caixa de cantos arredondados com um filete que grava a regra "tangentes" a partir de uma aresta de cima, com o painel do filete aberto |
| `FENKRA_DEMO_JANELA=saida_regra` | (B95) saída de 8° gravada pela regra "tangentes" a partir de uma parede da caixa de cantos arredondados; painel aberto com a regra e "Soltar a regra" |
| `FENKRA_DEMO_JANELA=espessura_regra` | (B95) espessura de 2 mm gravada pela regra "tangentes" a partir de uma parede da caixa de cantos arredondados: paredes e cantos engrossam juntos; painel aberto com a regra |
| `FENKRA_DEMO_JANELA=aplicar_continuar` | (B20) filete novo aberto, com "Aplicar e continuar" na barra do comando |
| `FENKRA_DEMO_JANELA=ajuda_f1` | (B60) a janela Ajuda do comando que o F1 abre sobre o botão, aqui a do Filete |
| `FENKRA_DEMO_JANELA=reparo_candidatas` | (B15) casca com a face perdida (ponto 3 mm acima do topo) e o Assistente de reparo aberto, com as candidatas numeradas no 3D (use com `FENKRA_DEMO_EXEMPLO=0`) |
| `FENKRA_DEMO_JANELA=passo_a_passo` | (B59) dois cliques em ◀ na barra de status: o objeto em trabalho volta dois comandos (árvore, barra de status e peça na mesma posição; use com `FENKRA_DEMO_EXEMPLO=0`) |
| `FENKRA_DEMO_JANELA=scan` | (B59) modo Scan ligado, olhando a peça no primeiro comando sólido; a barra de status diz até onde e mantém o objeto em trabalho |
| `FENKRA_DEMO_SECOES=1` | (B130, B305) com `FENKRA_DEMO_PROJETO=1`, abre já expandidas as seções Ramos e mesclagem, Detalhes da qualidade e Regras do perfil do painel do projeto |
| `FENKRA_DEMO_COMPARAR=1` | (B237) abre Comparar com um alvo usando como alvo a mesma peça com o primeiro parâmetro 5% maior: medidas, furos por diâmetro, mapa de distância e marcas |
| `FENKRA_DEMO_ACESSO=1` ou `gerada` | (B136) comando Escada e guarda-corpo aberto ao lado de uma plataforma, com a prévia das linhas no 3D; `gerada` já põe a escada de dois lances (4,4 m) na peça, sem o painel |
| `FENKRA_DEMO_TUBULACAO=<rota\|conexoes\|isometrico\|chicote\|molde>` | (B127, B128, B138, B574) peça com rota de tubo, rasgo e chicote, e o comando Tubulação e chicote aberto na aba pedida |
| `FENKRA_DEMO_FOTO=<arquivo.png>` | grava a janela depois de 9 s e fecha o programa |
| `FENKRA_DEMO_CATALOGO=<pasta>` | fotografa todos os comandos do registro e os menus de família, um processo por comando, em `<pasta>/<bancada>/<icone>.png` e `menu_<familia>.png`, com `indice.json` (nome, explicações, painel, avisos, e por que nada abriu). Rodar de novo retoma o que falta. Não abre diálogo de arquivo. `FENKRA_DEMO_CATALOGO_GRUPO=<bancada>[,<bancada>]` limita às pastas citadas. Rode com APPDATA, LOCALAPPDATA e USERPROFILE numa pasta temporária |
| `FENKRA_DEMO_PROXIMO=1` | (B441) com uma peça aberta, mostra na barra de baixo os próximos comandos sugeridos, como se o último item tivesse acabado de sair do comando Sketch |
| `FENKRA_DEMO_ARVORE=solta` | (B447) árvore solta e deslocada para a direita e para baixo: ela é cortada pela borda da coluna, sem desenhar sobre a área 3D |
| `FENKRA_DEMO_PROPRIEDADES=1` | (B435) abre o painel Propriedades do comando aberto (nome, estado, suprimido, suprimir quando, aparência e o quadro de entradas) ou, sem comando, as propriedades da peça com as informações do modelo |
| `FENKRA_DEMO_SETA=1` | (B433) com um comando aberto, mostra a coluna da esquerda como fica depois de clicar na seta: a árvore no lugar dos campos, com Concluir e Cancelar à vista |
| `FENKRA_DEMO_POLIMENTO=<caso>` | abre uma peça de prova do polimento da superfície (B346): `esfera`, `cilindro`, `toro`, `superficie` (painel de dupla curvatura), `filete`, `bolso`, `filete_sup` |
| `FENKRA_DEMO_QUALIDADE=<desvio>,<ângulo>` | força a malha de trabalho, por exemplo `0.02,45` (a mais grossa aceita); `FENKRA_EXIBIR` também aceita `sombreado` e `render` |
| `FENKRA_DEMO_SEM_POLIMENTO=1` | não pede a malha de tela, para comparar; `FENKRA_DEMO_GIRO=<graus por quadro>` gira a câmera sem parar, para medir o quadro com `FENKRA_MEDIR_QUADROS` (a fase `placa` traz o tempo da placa de vídeo) |
| `FENKRA_DEMO_PMI=setas\|setas_painel\|cordao\|capturas` | (B368, B369) nota com uma seta para cada lado e o início das setas visível; o mesmo com o painel da nota aberto (seção Setas); solda z5 com o cordão engrossado; duas notas escolhidas juntas na árvore e três capturas |
| `FENKRA_DEMO_PMI=empilhamento` | (B126) quatro cotas em cadeia na placa (uma em H7) com o painel do empilhamento aberto: pior caso, RSS, Monte Carlo e contribuição |
| `FENKRA_DEMO_PMI=consultor` | (B38) planeza com referência e Ⓜ e perpendicularidade sem referência: as etiquetas do consultor junto dos quadros, com o que fazer e o botão de correção |
| `FENKRA_DEMO_PMI=cmd_<n>` | (B185) arma o comando de anotação n como o botão (0 linear, 1 raio, 2 diâmetro, 3 ângulo, 11 ordenada, 12 arco, 13 cadeia, 14 base, 15 chamada de feature, 17 cota inteligente), na placa sem anotações; com `FENKRA_DEMO_PAINEL=clique:x,y;pairar:x,y` os alvos são escolhidos pelo caminho do mouse e a captura mostra o fantasma com o valor |
| `FENKRA_DEMO_PMI_INSPECAO=1` | (B117) balões de inspeção do PMI 3D ligados, com o mesmo número que a folha dá ao que veio do 3D |
| `FENKRA_DEMO_PMI_ESQUEMA=mm\|geo\|aplicado` | (B192) abre o esquema de cotagem automático na peça: `mm` no modo Mais/Menos, `geo` no Geométrico, `aplicado` aplica o Mais/Menos e reabre no Geométrico (prévia com as que saem riscadas) |
| `FENKRA_DEMO_FUNDO_MOUSE=0.7,0.3` | (B605) mostra o clarão do fundo como se o mouse estivesse nessa fração da vista |
| `FENKRA_DEMO_PMI=sobrepostas` | (B405) duas notas e uma legenda na mesma âncora e no mesmo deslocamento: os rótulos descem até não se cobrirem |
| `FENKRA_DEMO_PMI=angulo\|chamada\|alcas` | monta uma só anotação e a deixa selecionada: ângulo entre planos com a alça do arco, nota de três pontas e dois vértices (com `FENKRA_DEMO_CAMERA=yaw,pitch,fator` aparece o aviso de chamada que se cruza), raio e nota com a alça de posição |
| `FENKRA_DEMO_JANELA=<nome>` | abre no segundo quadro o que só o mouse abriria: `salvar_como`, `empacotar`, `reparar` (gravam a peça numa pasta temporária com dois links), `salvar_como_novo` (B460: Salvar como na peça nunca salva; com `FENKRA_DEMO_PASTA` grava nela sem diálogo), `liberar` (com `FENKRA_DEMO_PROJETO=1`; cria uma montagem que usa a peça), `resumo` (com `FENKRA_DEMO_EST=1`), `roda`, `roda_editor`, `tabela`, `pmi_barra` e `pmi_fcf` (com `FENKRA_DEMO_PMI=1`), `pmi_baloes` (com `FENKRA_DEMO_ASM=1`: diálogo dos balões automáticos) e `pmi_legenda` (diálogo da legenda 3D), `daltonico` (liga a paleta segura) |
| `FENKRA_DEMO_JANELA=<nome>` | abre no segundo quadro o que só o mouse abriria: `salvar_como`, `empacotar`, `reparar` (gravam a peça numa pasta temporária com dois links), `liberar` (com `FENKRA_DEMO_PROJETO=1`; cria uma montagem que usa a peça), `resumo` (com `FENKRA_DEMO_EST=1`), `roda`, `roda_editor`, `tabela`, `pmi_barra` e `pmi_fcf` (com `FENKRA_DEMO_PMI=1`), `daltonico` (liga a paleta segura), `config_navegacao` (B322: Configurações na página de navegação, com o mouse 3D e o botão 2 ligado ao Filete), `face` (escolhe a face de cima do primeiro corpo, para ver o contorno do realce), `sketch_publicar` (sketch com retângulo, linha e ponto já publicados pelo menu do sketch), `curvas_ligadas` (três curvas ligadas de outra peça, a do meio selecionada) e `concluir` (abre e conclui o último comando, para conferir que nada fica selecionado) |
| `FENKRA_DEMO_JANELA=roda_face` | (B372) escolhe a face de cima do primeiro corpo e abre a roda: o conteúdo segue a bancada e a seleção (com `FENKRA_DEMO_CHAPA=1`, a roda da chapa com face) |
| `FENKRA_DEMO_JANELA=gerenciador` | (B378) o gerenciador Salvar e exportar; com `FENKRA_DEMO_DWG=1` as linhas do desenho ficam ativas |
| `FENKRA_DEMO_JANELA=peca` | (B408) o painel Propriedades da peça, o mesmo que abre ao clicar no nome da peça no topo da árvore; `FENKRA_DEMO_MATERIAL=<nome>` escolhe o material (um nome fora da tabela mostra o aviso) |
| `FENKRA_DEMO_SIMULAR=<protanopia\|deuteranopia\|tritanopia>` | com `FENKRA_DEMO_FOTO`, grava a captura como essa visão a veria |
| `FENKRA_DEMO_DICA=<ícone>` | (B278) desenha fixa a dica em camadas do comando, já na camada 2 (GIF do pacote ou animação do programa) |
| `FENKRA_DEMO_DICA_CAMPO=<rótulo>` | (B278) desenha fixa a dica do campo numérico: texto próprio, unidade e figura da cota |
| `FENKRA_DEMO_FURO=<escareado\|contrafurado\|simples>` | (B360) troca o tipo dos furos da peça aberta; com `FENKRA_DEMO_EXEMPLO=0` e `FENKRA_ABRIR=<nome do furo>`, mostra os campos do tipo logo abaixo dele |
| `FENKRA_DEMO_CHAPA=aba` ou `abaerro` | com `FENKRA_EDITAR=AbaUnificada`, abre o comando de aba unificado (o segundo com valores fora do limite); `FENKRA_DEMO_ABA=<n>` escolhe a aba do painel; `FENKRA_DEMO_MODO=2`, `3` ou `4` troca a aba para o modo curva, perfil ou superfície |
| `FENKRA_DEMO_CHAPA=canal` | canal em U sem comando de chapa e o Converter em chapa sobre ele (mapa de dobras); com `FENKRA_DEMO_PLANA=1` já aparece desdobrado; `FENKRA_DEMO_CHAPA=canto` com `FENKRA_EDITAR=FechaCanto` mostra a alça da folga do canto |
| `FENKRA_DEMO_CHAPA=spline` | (B03) dobra por linha numa spline: a parede segue a curva; com `FENKRA_DEMO_PLANA=1`, a planificada com a linha de dobra curva e o rótulo |
| `FENKRA_DEMO_CHAPA=linhas` / `linha_nova` | (B243, B249) dobra por linha, joggle e veneziana com nome fixo; `FENKRA_EDITAR=DobraLinha`, `Joggle` ou `Veneziana` abre o comando com a linha, as metades e as alças; `linha_nova` traz a dobra sem linha, no passo da face fixa |
| `FENKRA_DEMO_CHAPA=alivios` | (B582) alma que afina com furos de alívio em série; `FENKRA_EDITAR=Alivios` abre o painel e `FENKRA_DEMO_PLANA=1` planifica |
| `FENKRA_DEMO_CHAPA=planificada` | (B86) a peça de exemplo com veneziana, em aço carbono, planificada, com a janela de chapa aberta e a verificação da planificada já feita (blank, área, massa, dobras) |
| `FENKRA_DEMO_CHAPA=funil` | (B35) aba entre perfis (`FENKRA_EDITAR=Funil`); com `FENKRA_DEMO_PLANA=1`, planificada |
| `FENKRA_DEMO_CHAPA=animada` | (B304) janela de chapa com o controle de dobrar em `FENKRA_DEMO_DOBRA_PCT` (50 se faltar) e os glifos da ordem de dobra; `FENKRA_DEMO_ORDEM=repetida` põe as duas dobras no 1 |
| `FENKRA_DEMO_FAB=nesting` / `dobra` / `dobra3d` / `inviavel` | janela de fabricação da chapa: nesting, sequência sugerida, (B167) a mesma com a última dobra na máquina em 3D, ou (B173) a ordem dos glifos com uma matriz larga demais, com a dobra inviável marcada no 3D |
| `FENKRA_DEMO_PREVIA=<nome>` | abre um comando como novo, para ver a prévia fantasma: `ultimo` (último comando da peça de exemplo), `extrusao_sem_perfil` (B459: extrusão nova sem perfil, que só pede o perfil), `membro` (com `FENKRA_DEMO_EST`), `casca`, `espessura`, `rosca`, `nervura`, `plano`; da bancada Sólidos: `padrao_pontos`, `padrao_circular` e `padrao_curva` (pontos clicáveis, setas e arco), `revolucao_ate` (o giro para na parede do bloco), `edicao_substituir` (o topo do bloco vira uma calota), `parametro_medido` (um pino com o dobro da altura medida do bloco), `espelho` (plano do espelho), `furo_guia` (o guia pousa no centro da face de cima), `filete_tangente` (cadeia tangente realçada), `filete_grande` (raio que não cabe: erro junto da seta e superfície tentada), `escareado_casca` (casca abrindo o escareado), `dois_lados`, `saida`, `primitiva_base`, `mover_corpo`, `escala_corpo` (alças 3D), `varredura_cantos` (B350: tubo oco numa guia com cantos, a seção gira em cada canto; com `FENKRA_DEMO_CONCLUIR=1` mostra o sólido); os comandos de superfície têm `sup_dividir`, `sup_aparar`, `sup_filete`, `sup_paralela`, `sup_tangente`, `sup_intersecao`, `sup_curva_combinada`, `sup_varredura`, `sup_engrossar`, `sup_corpo`, `sup_regioes`, `sup_regioes_manter`, `sup_conectores`, `sup_concordancia`, `sup_conectar`, `op_curar` (B535: tiras planas refeitas como uma face lisa), `sup_spline` (com `FENKRA_DEMO_SPLINE=1`, já escolhe o segundo ponto e liga o pente) |
| `FENKRA_DEMO_PREVIA=<nome>` | abre um comando como novo, para ver a prévia fantasma: `ultimo` (último comando da peça de exemplo), `membro` (com `FENKRA_DEMO_EST`), `casca`, `espessura`, `rosca`, `nervura`, `plano`; os comandos de superfície têm `sup_dividir`, `sup_aparar`, `sup_filete`, `sup_paralela`, `sup_tangente`, `sup_intersecao`, `sup_curva_combinada`, `sup_varredura`, `sup_engrossar`, `sup_corpo`, `sup_regioes`, `sup_regioes_manter`, `sup_conectores`, `sup_concordancia`, `sup_conectar`, `op_curar` (B535: tiras planas refeitas como uma face lisa), `sup_spline` (com `FENKRA_DEMO_SPLINE=1`, já escolhe o segundo ponto e liga o pente) |
| `FENKRA_DEMO_FERRAMENTAL=dobradeira` / `puncao` / `matriz` / `tocha` / `soquete` / `chave` | (B171) janela Máquinas e ferramentas aberta na categoria |
| `FENKRA_DEMO_PREVIA=sup_*` (preenchimento e alças) | `sup_preencher` (G1 em volta de um buraco de esfera; com `FENKRA_EXIBIR=zebra` mostra a junção), `sup_preencher_g0`, `sup_preencher_aberto` (bolas nas pontas e rótulo da folga), `sup_offset`, `sup_offset_neg`, `sup_offset_dois`, `sup_offset_curva`, `sup_extrusao`, `sup_revolucao`, `sup_cilindro`, `sup_tubo`, `sup_extrapolar`, `sup_ponto`, `sup_loft_solido` |
| `FENKRA_DEMO_ASM=biblioteca` / `biblioteca_inserido` / `biblioteca_ponto` / `biblioteca_solto` | painel Biblioteca de normas aberto com o M6 escolhido (B374); `biblioteca_inserido` já traz um item em cada modo (em furo, em ponto e solto); `biblioteca_ponto` e `biblioteca_solto` armam o modo com o cursor parado, para ver o fantasma. `biblioteca_rolamento` (B396) abre a ficha do rolamento 6010 e larga o 6010 e o 6005 soltos na montagem. `biblioteca_furo_perdido` (B461) põe o M6 no primeiro furo da placa base, tira os furos da peça e deixa selecionada a concêntrica do parafuso, marcada como perdida, com o Reancorar no painel. `FENKRA_DEMO_ASM=preencher` (B248) abre Preencher furos com o fantasma e o rótulo de cada pilha candidata. `FENKRA_DEMO_ASM=biblioteca_ficha_<id>` (B51, B398) abre a ficha da família no tamanho do meio e larga esse item solto; `biblioteca_b51` larga lado a lado as famílias novas do B51 (escareado, panela, ombro, prisioneiro, porca com aba, arruelas dentada e de cunha, Allen em polegada). `biblioteca_b44` (B44, B45) abre a ficha do cilindro ISO 15552 e larga lado a lado o cilindro e os rolamentos das séries 68, 69, 160, 72, NU2 e 302. `biblioteca_b46` (B46) abre a ficha do trilho de guia linear HGR e larga o HGR25R solto. `biblioteca_b43` (B43) abre a ficha do rebite AN470 e larga lado a lado os rebites AN470 e AN426, as porcas AN310, AN315 e MS21042 e o parafuso AN. `biblioteca_b45` (B45) abre a ficha do minicilindro ISO 6432 e larga o ISO 6432 Ø16 e o ISO 15552 Ø100 (o tamanho do meio de cada série). `biblioteca_b46b` (B46) abre a ficha do patim HGH e larga o patim, o trilho, a porca e o fuso de esferas do meio de cada série. `FENKRA_DEMO_ASM=preencher_polegada` abre Preencher furos com o Allen ASME B18.3; `preencher_sem_tamanho`, com o parafuso de ombro ISO 7379, deixa os furos de folga sem tamanho, em âmbar com o motivo. `FENKRA_DEMO_BUSCA=<texto>` (B241) já escreve a busca do navegador. `FENKRA_DEMO_ASM=transmissao` com `FENKRA_DEMO_TRANS=corrente_219` (B395) abre a transmissão do kart: corrente 219, pinhão de 11 e coroa de 82 dentes, com o aviso da largura provisória. Com `FENKRA_DEMO_PAINEL=rolar:x,y,dy` o painel rola como com a roda |
| `FENKRA_DEMO_ASM=biblioteca` / `biblioteca_inserido` / `biblioteca_ponto` / `biblioteca_solto` | painel Biblioteca de normas aberto com o M6 escolhido (B374); `biblioteca_inserido` já traz um item em cada modo (em furo, em ponto e solto); `biblioteca_ponto` e `biblioteca_solto` armam o modo com o cursor parado, para ver o fantasma. `biblioteca_rolamento` (B396) abre a ficha do rolamento 6010 e larga o 6010 e o 6005 soltos na montagem. `FENKRA_DEMO_ASM=preencher` (B248) abre Preencher furos com o fantasma e o rótulo de cada pilha candidata. Com `FENKRA_DEMO_PAINEL=rolar:x,y,dy` o painel rola como com a roda |
| `FENKRA_DEMO_INTERF=<nomes>` | (B388) com uma montagem aberta por `FENKRA_ABRIR=<.fka>`, abre o painel de interferências quando a vista assenta, analisa com os subconjuntos abertos em peças e escolhe o primeiro item cujo título tem todos os nomes separados por vírgula (`EX-01,RD-02`); `1` só abre a lista |
| `FENKRA_DEMO_ASM=engrenagens_verificar` / `engrenagens_rebaixo` | (B52) janela Engrenagens na aba Verificar do par 20×40 com 3 kW e contato admissível de 1100 MPa; ou na aba Projeto com o pinhão de 10 dentes sem correção, para ver o x mínimo em destaque e o botão Usar o mínimo |
| `FENKRA_DEMO_ASM=fileira` / `fileira_simples` / `fileira_pino` / `fileira_parafuso` / `fileira_pronta` / `fileira_500` / `fileira_fim` / `fileira_estacoes` | (B621) painel curvo com duas linhas alternadas de rebite embutido e o comando aberto; `fileira` tem um pulado e um trocado; `_pino` e `_parafuso` trocam o tipo; `_pronta` conclui e fura; `_500` conclui com 500 rebites, sem furar; `_fim` rola o painel até o fim; `_estacoes` põe duas nervuras como estações, com a conferência de ferramenta ligada e quatro pontos acusados. `fixadores_fileira` e `fixadores_fileira_parafuso` abrem o Assistente de prendedores numa fileira pronta, a segunda com o comprimento curto de propósito |
| `FENKRA_DEMO_ASM=tangente` / `largura` / `espelho` / `espelho_pronto` | (B615) rolo sobre a placa e lingueta no rasgo, com o comando de restrição aberto e o fantasma no lugar; suporte sem simetria no painel Espelhar componente, que propõe a peça oposta; `_pronto` já aceitou |
| `FENKRA_DEMO_ASM=reusar` / `reusar_pronto` / `sob_pedido` / `rapida` | (B497) parafuso num furo de quatro com o Reusar padrão aberto, ou já montado nos quatro; parafuso afastado com duas restrições pendentes na árvore; restrição rápida aberta, esperando o primeiro clique |
| `FENKRA_DEMO_ASM=varrido` / `varrido_envelope` | (B122) placa que gira 90° em volta de um furo e passa a 4,31 mm de uma placa fixa: painel com o gráfico e o mecanismo no ponto crítico, ou com o envelope já criado |
| `FENKRA_DEMO_DWG=explosao` | (B498) pilha de quatro placas na folha: montada à esquerda, explodida só na vista da direita, com balões pela ordem da árvore, lista de peças e o painel da vista aberto |
| `FENKRA_DEMO_ASM=explosao_muda` | a peça anda 60 mm depois da explosão aplicada: as linhas têm de ir junto |
| `FENKRA_DEMO_ASM=limites_trajeto` | ponto em curva com a faixa desenhada sobre a própria trajetória |
| `FENKRA_DEMO_ASM=encaixe_restricao` | pontos de encaixe no comando de restrição, com o giro de 90° pedido |
| `FENKRA_DEMO_ASM=geometria` | plano da montagem no grupo da árvore e o contato preso a ele |
| `FENKRA_DEMO_ASM=cadeia` / `caixa_solta` | dois pares em cadeia, ou o diferencial de caixa solta, com a janela de simulação aberta |
| `FENKRA_DEMO_ASM=transmissao` com `FENKRA_DEMO_TRANS=caixa_solta` ou `FENKRA_DEMO_TRANS_MEDIDA=1` | comando de transmissão no diferencial solto, ou com os dois pontos da distância já clicados no 3D |
| `FENKRA_DEMO_ASM=transmissao` com `FENKRA_DEMO_TRANS=corrente_usinada` | (B342, B345) corrente ANSI 40, pinhão de 15 e coroa de 45, com rasgo e parafuso de fixação no pinhão e furos de alívio e rasgo na coroa, na prévia e no painel de usinagens |
| `FENKRA_DEMO_ASM=calculo_rolamento` / `calculo_engrenagem` / `calculo_estriado` / `calculo_inserido` | (B110, B111) painel Cálculo de projeto na aba de rolamento (com C e C0 de exemplo, não embutidos), engrenagem ou estriado; `calculo_inserido` insere a mola e o eixo e cubo do ajuste na montagem e abre a aba Mola |
| `FENKRA_DEMO_JANELA=diagnostico` com `FENKRA_DEMO_DIAG=reordenar\|substituir\|isolar\|pais` | peça com as falhas do painel Diagnóstico; a variável faz o que o botão faria, para ver o depois |
| `FENKRA_DEMO_ASM=resolver` | janela Resolver referências com um componente de dois candidatos e um arquivo sumido |
| `FENKRA_DEMO_IMPORTAR=<arquivo>` | abre o painel de importação com o arquivo, sem o seletor; o `fenkra-conv` precisa estar ao lado do executável; com `FENKRA_DEMO_IMPORTAR_OK=1`, confirma sozinho e mostra o relatório |
| `FENKRA_DEMO_SKETCH=<caso>` | abre um sketch pronto com o estado que só o mouse daria: `retangulo`, `canto` (painel do comando), `setas`, `pegas`, `barra`, `conflito`, `sombra`, `regiao` (quadrado dentro de retângulo, vizinho e cadeia aberta), `oculto`, `fatia`, `poligono`, `chanfro`, `copia`, `aparar`, `estender`, `aparar_shift`, `janela`, `cruzada`, `cadeia`, `cadeia_offset`, `snap`, `arraste`, `arraste_ctrl`, `inferencia`, `perpendicular`, `cota_raio`, `cota_diametro`, `cota_angulo`, `cota_suplemento`, `vinculo_tipo`, `vinculo_pontos`, `vinculo_quebrado`, `origem` (painel Origem e eixos, origem no centro da face lateral e H em Y), `origem_escolha` (escolhendo o centro da face, com a prévia da origem), `padrao6`, `padrao8` e `padrao_linear` (B613: cópias com a etiqueta de quantidade), `elipse` (eixos cotados), `cota_sobra` (B617: cartão da cota que não cabe), `dominios` (B578: sketch fechado, com a subárvore e uma extrusão só do domínio) |
| `FENKRA_DEMO_PREVIA=rosca_furo\|rosca_furo_modelada\|rosca_interna` e `FENKRA_DEMO_CONCLUIR=1` | rosca em furo (B351): bloco com furos de rosca cosmética (escareado à direita, passante à esquerda) e o comando aberto sobre um furo de rosca modelada (só linhas na edição); `rosca_interna` abre o comando Rosca na face de um furo escareado; `rosca_m16` (B373) mostra um furo M16x2 já roscado, com chanfro de entrada e início a 120°, e abre um segundo furo igual no painel; `rosca_m16_aberto` abre só o painel do furo M16x2; `FENKRA_DEMO_CONCLUIR=1` conclui o comando logo depois de aberto e mostra o sulco real |
| `FENKRA_DEMO_PREVIA=molde` | (B129) pote de paredes inclinadas com o comando Molde aberto e as metades afastadas 90 mm |
| `FENKRA_DEMO_PREVIA=boss\|snap\|grelha\|lip\|ranhura` | recursos de plástico (B148): caixa injetada com a regra plástica ABS e o recurso aberto como novo (boss alto com nervuras e inserto, dois snap-fits com a leitura da deformação, grelha cruzada na parede, lip e ranhura na borda) |
| `FENKRA_DEMO_PREVIA=passo_<mm>` e `FENKRA_DEMO_PASSO=1` | caixa com esse lado e a extrusão aberta; a seta mostra o salto do arrasto em mm e em pixels |
| `FENKRA_DEMO_PREVIA=plano_<mm>` e `FENKRA_DEMO_INVERTER=1` | (B228) cubo com esse lado e o plano deslocado de 0,4 lado aberto: retângulo translúcido, seta, rótulo e botão de inverter; com `FENKRA_DEMO_INVERTER=1` o botão é apertado uma vez |
| `FENKRA_DEMO_PREVIA=ponto_xyz` | (B228) ponto por coordenadas aberto: três setas, três planos e a esfera de posição no meio |
| `FENKRA_DEMO_AJUDAR=<mensagem>` | (B677) abre a janela "Ajudar a corrigir" com essa mensagem de falha |
| `FENKRA_DEMO_JANELA_NATIVA=<painel>` | (B366) abre o painel (`comando`, `curso`...) numa janela nativa própria, à direita, cobrindo menos da metade da principal (a foto do `FENKRA_DEMO_FOTO` só pega a principal; a nativa se captura pela janela do sistema) |
| `FENKRA_DEMO_CURSO=tutoriais` | (B376) painel do curso na aba Tutoriais; `aula:tut_flange` abre um tutorial |
| `FENKRA_DEMO_SKETCH_CURSOR=x,y` | com `FENKRA_DEMO_SKETCH`, põe o cursor nessas coordenadas do plano do sketch |
| `FENKRA_DEMO_SKETCH_GESTO=<passos>` | com `FENKRA_DEMO_SKETCH`, manda eventos de ponteiro crus para o app, no caminho do mouse de verdade: `clique:x,y`, `shift:x,y`, `ctrl:x,y` e `arrasto:x0,y0,x1,y1`, separados por `;`, em coordenadas do plano do sketch. Começa 5 s depois de abrir; a seleção de cada passo sai na saída de erro |
| `FENKRA_DEMO_PAINEL=<passos>` | manda eventos de ponteiro crus, em pontos da janela, para mexer nos painéis como o mouse mexeria (B358): `clique:x,y`, `arrasto:x0,y0,x1,y1` (aperta, move e solta) `segura:x0,y0,x1,y1` (deixa o botão apertado, para capturar a sombra do encaixe ou um redimensionamento em andamento) e `rolar:x,y,dy` (roda do mouse sobre o ponto; `dy` negativo desce o conteúdo) e `pairar:x,y` (leva o ponteiro ao botão e para ali, para capturar a dica: com 5 s parado aparecem a animação e o passo a passo; `config.json` com `"dica_simples": true` mostra a dica simples); `ctrl:x,y` e `shift:x,y` (clique com o modificador, B368) e `tecla:F2` (aperta e solta a tecla pelo nome do egui: `F2`, `Escape`, `Enter`, `Tab`), separados por `;`. Começa 4 s depois de abrir |
| `FENKRA_DEMO_ENCAIXE=1` | abre um tubo redondo oblíquo encaixado noutro (B155), com a janela de cantos e o cartão do encaixe abertos; `=folga` mostra também o rótulo flutuante da folga |
| `FENKRA_DEMO_LIMITE=<x\|y\|z>:<mm>[:estender]` | com `FENKRA_DEMO_EST=1`, abre a janela de cantos com a seção de aparar/estender até limite (B37) e o plano escolhido |
| `FENKRA_DEMO_CORTE_TUBO=<0..1>` | (B163) abre a janela do caminho de corte do tubo com o cabeçote nessa posição; use com `FENKRA_DEMO_ENCAIXE=1` |
| `FENKRA_DEMO_PORTICO=<n\|v\|m\|d\|s>` | (B114/B115, B631) `s` abre um pilar com três soldas, uma reprovada, e a verificação delas; os outros abrem um pórtico de exemplo (dois pilares engastados e viga, carga na viga, força no topo e peso próprio) com a janela da análise e o diagrama N, V, M ou a deformada no 3D |
| `FENKRA_DEMO_REFORCO=<triangular\|chanfrado\|poligonal>` | L de tubo quadrado com placa de extremidade e reforço na aresta de encontro (B255); com `FENKRA_EDITAR=Reforço1` ou `Placa1` abre o painel |
| `FENKRA_DEMO_QUADRO=1` | quadro de tubo com longarinas dobradas e travessas em Encaixe no meio de um trecho e num nó de dobra, com a lista de corte aberta (B387, K-09) |
| `FENKRA_DEMO_GOMOS=1` | L de tubo redondo com corte simples em quatro gomos (B326); com `FENKRA_EDITAR=Membro` abre o painel do nó |
| `FENKRA_DEMO_SOLDA=<cosmetico\|solido\|intermitente>` | tubo contra placa com o cordão de filete (B285) |
| `FENKRA_DEMO_ESTADO=<nome>` | força o estado na barra: `sem`, `liberada`, `editado`, `leitura` ou `conflito` |
| `FENKRA_DEMO_PROJETO=1` | abre um projeto de exemplo com o painel à vista; `comparar` já mostra a comparação com a revisão; `versoes` (B214) abre a janela Comparar versões v1 ↔ v2, com o estado e os metadados de cada versão |
| `FENKRA_DEMO_PROJETO=liberacao` | (B141) projeto com um pedido de mudança aprovado e com aviso emitido, outro aberto, e a janela Mudanças e liberação; `FENKRA_DEMO_LIBERACAO_ABA=1` mostra a aba do pacote já gerado pelo aviso ECN-0001 |
| `FENKRA_DEMO_PROJETO=fabrica` | (B612) projeto com quadro e duas chapas liberados e a janela na aba Pacote de fábrica; `FENKRA_DEMO_FABRICA=faltas` mostra o aviso de dado que falta |
| `FENKRA_DEMO_PROJETO=arvore` | (B364) projeto do kart com subconjuntos, peças liberadas e em trabalho, a janela Árvore do produto aberta e as miniaturas geradas; `FENKRA_DEMO_ARVORE_CARTAO=<PN>` mostra o cartão daquele nó como se o mouse estivesse em cima e `FENKRA_DEMO_ARVORE_FOCO=<nome>` entra na montagem |
| `FENKRA_DEMO_SECAO=1` | liga o corte de seção na prévia da casca |
| `FENKRA_DEMO_ARQUIVO=<caminho>` | abre esse `.fkp`, `.fka` ou `.fkd` ao iniciar |
| `FENKRA_DEMO_APARENCIA=preto\|branco\|<RRGGBB>` | pinta a peça aberta com essa cor (B425), para conferir o contraste dela com o fundo; combine com `FENKRA_DEMO_TEMA` |
| `FENKRA_DEMO_APRESENTACAO=1` | esconde a origem (planos e eixos) da peça aberta, para a captura sair limpa (B430) |
| `FENKRA_DEMO_CUSTOS=1` / `modelo` | (B118) abre o painel Custos com os preços de exemplo e lote 10, sem ler o modelo da pessoa; `modelo` já mostra os preços. Vale na peça e, com `FENKRA_DEMO_ASM=custos`, numa mesa com subconjunto, item comprado sem preço e a lista de peças estruturada |
| `FENKRA_DEMO_SEQUENCIA=1` com `FENKRA_DEMO_ASM=instrucoes` | (B168) seção Caminho e aperto aberta no passo dos pinos, já conferindo |
| `FENKRA_DEMO_TOCHA=1` com a demonstração do cordão | (B174, B167) painel do cordão com o teste da tocha ligado e um tubo vizinho no caminho |
| `FENKRA_DEMO_ASM=instrucoes` / `instrucoes_aviso` / `instrucoes_vazio` | (B124) caixa com pinos e tampa em três passos, no segundo; `_aviso` tira a tampa e acrescenta uma peça sem passo; `_vazio` começa sem passos |
| `FENKRA_DEMO_SIMULACAO=<vazio\|condicoes\|resultado\|deslocamento\|seguranca\|velho\|validacao\|sondas\|modos\|calor\|flambagem\|fadiga\|topologia\|calculix>` | (B159) abre a bancada Simulação com o suporte de exemplo: sem estudo, com a força aberta para editar, com o resultado de cada mapa, com o resultado desatualizado por uma mudança na peça, ou com os casos de resposta conhecida rodando (`validacao`, B195), ou com dois pontos de leitura e o gráfico entre eles (`sondas`, B193), ou com a vibração ou o calor calculados (`modos` e `calor`, B194). `flambagem`, `fadiga` (com curva S-N só para a imagem), `topologia` e `calculix` abrem a análise extra depois do resultado e começam a conta (B160, B133, B132) |
| `FENKRA_DEMO_ESCOAMENTO=<vazio\|condicoes\|resultado\|pressao\|corte\|fora\|limite\|dominio>` | (B603) abre o escoamento com o bocal de exemplo; `dominio` calcula e abre as seções de metas e de domínio de fluido (B196, B161) |
| `FENKRA_DEMO_REVERSA=<vazio\|nuvem\|alinhar\|regioes\|cilindro\|secao\|mapa>` | (B158) abre a Engenharia reversa com uma peça medida de exemplo: sem malha, com a nuvem, com três pares de pontos, com as regiões separadas, com o cilindro escolhido, com o corte em z = 22 ou com o mapa de desvio do cilindro |
| `FENKRA_DEMO_REVERSA=livre` | (B175) a mesma tela com uma lombada e a superfície NURBS já ajustada |
| `FENKRA_DEMO_COMPOSITOS=<vazio\|molde\|camada\|todas\|corte\|cisalhamento\|solido>` | (B622) abre a bancada Compósitos com o painel curvo de exemplo: sem laminado, no passo do molde, com o reforço escolhido, com as camadas separadas, em corte ou com o sólido gerado; `cisalhamento` usa um painel de dupla curvatura. `FENKRA_DEMO_COMPOSITOS_PASSO=<3 a 5>` rola o painel até o passo |
| `FENKRA_DEMO_ERGONOMIA=<vazio\|corpo\|postura\|alcance\|longe\|conforto\|avaliacao\|animacao>` | (B152, B178, B208, B209) abre a bancada Ergonomia com o posto de exemplo: sem manequim, em cada passo do painel, com a mão presa num ponto fora do alcance, curvado com o mapa de cores ou no meio da sequência |
| `FENKRA_DEMO_PESSOA=<pasta\|tocar>` | (B676) com `FENKRA_DEMO_ARQUIVO=<montagem.fka>`, abre a bancada Ergonomia no primeiro manequim com sequência e grava `quadro_NNNN.png` na pasta, 24 por segundo de animação, com `pronto.txt` no fim; `tocar` só toca. O ângulo vem de `FENKRA_DEMO_CAMERA` |
| `FENKRA_DEMO_VERIFICAR=1` | abre o painel Verificar requisitos com um requisito de cada tipo (se a peça não declarar nenhum) e já confere (B418) |
| `FENKRA_SEM_CACHE_FORMA=1` | desliga o cache em disco da conversão da forma livre, para medir ou capturar o progresso (B426); `FENKRA_CACHE_FORMA=<pasta>` troca a pasta do cache |
| `FENKRA_DEMO_PARAM=1` | na montagem aberta, abre os parâmetros da montagem com o primeiro valor publicado por uma peça já ligado (B409): linha travada com a origem e o botão Soltar |
| `FENKRA_DEMO_FLEX=1` | na montagem, abre o painel do primeiro subconjunto, com o mecanismo dele (B422); `FENKRA_DEMO_FLEX=<nome>,<valor>` abre o subconjunto cujo nome contém `<nome>` e põe a primeira junta dele no valor (graus ou mm), como o campo do painel faria |
| `FENKRA_DEMO_CAM=<modo>` | abre a bancada Usinagem com a placa de exemplo (B308): `preparo`, `operacoes`, `vazio`, `simular` (no meio do corte), `erro` (parada na batida do porta-ferramenta), `comparar`, `gcode`, `laser`; `superficie` com a lombada do acabamento esférico (B588); com o eixo de exemplo do torno (B587): `torno`, `torno_vazio`, `torno_operacoes`, `torno_simular`, `torno_gcode` |
| `FENKRA_ABRIR=<nome ou arquivo>`, `FENKRA_BANCADA=sup` | com um nome, abre o comando ou a anotação com esse nome na peça aberta; com o caminho de um `.fkp`, `.fka` ou `.fkd`, abre o arquivo (B390). `FENKRA_BANCADA=sup` abre a bancada de Superfícies |
| `FENKRA_EN=1` | interface em inglês |

## Release

1. Subir a versão na linha 14 do `Cargo.toml` (`0.1.0-alpha.N`).
2. Commit e tag `v0.1.0-alpha.N`.
3. Fechar o app e rodar `powershell -ExecutionPolicy Bypass -File scripts\release.ps1`
   → `dist\Fenkra-<versão>-windows-x64\` e o `.zip`.
4. Commit do `Cargo.lock` atualizado.

## Versionamento no git

- Branch de trabalho: `develop` (remoto `origin` = `github.com/JvDNasci/fenkra`); `main` recebe as releases.
- Um commit por item de backlog, mensagem em português, citando o ID (`DR-20`, `BM-SKT-03`…).
- Ícones novos: gerar com `scripts/gerar_icones.py` numa pasta temporária e copiar **só os nomes novos**.
- Textos novos da interface sempre com tradução em `crates/fenkra-app/src/i18n.rs`.

Comando sem caso no gravador: `python -I scripts/media/fotos.py --exe <fenkra.exe> --trabalho <pasta>` monta o GIF
com capturas reais dos estados listados em `docs/media/fotos.json` (roteiro `externo`).

## CI e licenças

`.github/workflows/ci.yml` roda em cada commit e não publica nada. Sem OpenCASCADE: clippy e testes. Com OpenCASCADE: testes e corpus. Licenças: `cargo deny check licenses bans sources` e a lista do cargo-about.

Todo fonte abre com o cabeçalho SPDX. Aplique com `python scripts/spdx.py` e confira com `python scripts/spdx.py --verificar`; o teste `crates/fenkra-app/tests/spdx.rs` reprova arquivo sem cabeçalho.
