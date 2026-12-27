# Servidor MCP do Fenkra

**Português** · [English](mcp.en.md)

`fenkra-mcp` deixa um agente reconstruir uma peça por comandos: ele lê um STEP, monta a árvore, compara com o alvo e
corrige. O resultado é árvore de verdade, com esboços cotados e parâmetros, não um corpo importado.

Roda só na sua máquina, por stdio. O programa não abre conexão de rede. Quem manda dados para um modelo é o cliente
que você usa, e por isso o aceite abaixo existe.

## Como ligar

O jeito mais curto: no terminal, na pasta do Fenkra, rode o comando abaixo e cole o resultado na configuração de
servidores MCP do seu programa de IA. Ele só mostra o texto, não grava nada.

```bash
fenkra-mcp --configuracao --pasta C:/projetos/minha-peca
```

A pasta precisa existir. É a única que a IA consegue ler e gravar.

O cliente MCP inicia o servidor. Na configuração dele, informe o programa e os argumentos:

```json
{
  "mcpServers": {
    "fenkra": {
      "command": "C:/Fenkra/fenkra-mcp.exe",
      "args": ["--pasta", "C:/projetos/reconstrucao"]
    }
  }
}
```

| Argumento | O que faz |
|---|---|
| `--pasta DIR` | Obrigatório. Única pasta que o servidor lê e grava |
| `--liberar-step` | Aceite explícito: o que for lido de um STEP pode ir para o modelo do cliente |

## O STEP não sai sem o seu aceite

O servidor não sabe se o modelo do outro lado é local, e tudo o que uma ferramenta devolve chega a esse modelo. Por
isso `consultar_step` e `comparar_alvo` são recusadas, com o código `step_bloqueado`, até você iniciar o servidor com
`--liberar-step`. Use a opção com um modelo local, ou se concordar em mandar esses dados a um modelo remoto.

O aceite fica na linha de comando porque só você a escreve: nenhuma ferramenta o liga. O arquivo em si nunca é
enviado, só o resumo geométrico (medidas, faces, arestas, furos). Esse resumo descreve a peça, então trate-o como dado
do cliente.

**Limite conhecido:** o bloqueio vale para arquivos STEP. Uma peça `.fkp` que já tenha um corpo importado abre em
`abrir_peca`, e as medidas dela chegam ao modelo. Não deixe na pasta o que não deve ser lido.

## Ferramentas

| Ferramenta | Para quê |
|---|---|
| `consultar_step` | Caixa, massa, faces, arestas, planos, cilindros e furos de um STEP. Pede aceite |
| `nova_peca`, `abrir_peca` | Começar do zero ou abrir `.fkx` e `.fkp` |
| `listar_parametros`, `definir_parametro` | Parâmetros da peça |
| `criar_plano`, `criar_esboco` | Plano deslocado, girado num eixo ou sobre uma face plana da peça (aba inclinada); esboço com geometria, restrições e cotas |
| `extrudar`, `furar`, `filetar`, `chanfrar` | Os comandos de modelagem |
| `desfazer` | Volta o último comando que mudou a peça |
| `recalcular`, `medir`, `topologia_modelo` | Status, medidas e topologia da peça em edição |
| `ver` | Imagem da peça sem aplicativo aberto, por vista (ou quatro de uma vez), com corte por plano e zoom; volta como imagem |
| `comparar_alvo` | Checador de similaridade contra o STEP alvo. Pede aceite |
| `salvar_peca`, `exportar_step`, `exportar` | Gravar na pasta (STEP ou o formato da extensão). Nunca sobrescreve sem `sobrescrever` |
| `soldar`, `lista_de_solda` | Cordão de filete entre faces e a lista dos cordões |
| `soldar_juntas` | Um cordão em cada junta onde um membro encosta em outro; pula a que já tem cordão. O filete é informado, não dimensionado |
| `escada_guarda_corpo` | Escada ou guarda-corpo de plataforma, com a conferência geométrica do Anexo III da NR-12 |
| `analisar_estrutura`, `interferencias` | Análise de barras com verificação do aço, escada e guarda-corpo ligados por encosto e envoltória das combinações (pré-dimensionamento: quem aprova é o engenheiro), e peças que ocupam o mesmo espaço |
| `editar_membros` | Perfil, orientação e encaixe de vários membros de uma vez |
| `verificar_soldas` | Aproveitamento de cada cordão com os esforços do pórtico, ou o motivo de não dar para verificar |
| `detalhar` | Desenho 2D completo em PDF, SVG, DXF ou DWG |
| `criar_desenho`, `adicionar_vista`, `cotar`, `anotar_solda`, `balonar`, `adicionar_tabela`, `estado_desenho`, `exportar_desenho`, `salvar_desenho` | O mesmo desenho em passos |
| `ajuda` | Campos e exemplo de cada comando |
| `revolucionar`, `criar_padrao`, `espelhar`, `criar_casca`, `criar_primitiva` | Geradas do esquema publicado da árvore (B420): cada `tipo` de comando do formato sem ferramenta escrita à mão vira uma, com o esquema de entrada tirado do arquivo. Tipo novo no formato chega como `adicionar_<tipo>` |
| `selecionar` | Seleção semântica: em palavras (`descricao`: "face superior", "aresta mais longa", "maior face", "furos de 8 mm") ou por campos: lado (topo, base, frente, tras, esquerda, direita ou normal), tipo, raio, ordem por comprimento ou área e o mais perto de um ponto. Empates vêm todos. Devolve `pontos` para filetar, chanfrar, criar_aba e criar_casca |
| `reconhecer_features` | Furos, filetes e chanfros inferidos da geometria da peça em edição |
| `verificar` | Requisitos da peça (B418), declarados nela ou passados na chamada: massa, furos, folga, interferência, caixa e propagação de parâmetro, com resultado por requisito |
| `consultar_biblioteca` | Famílias de fixadores, tamanhos, medidas e faixa do furo de passagem |
| `inserir_da_biblioteca` | Gera a peça normalizada (família, tamanho, comprimento), grava o `.fkp` na pasta e, com montagem em edição, insere como componente. Arquivo igual que já existe é reusado; outro no mesmo nome é recusado |
| `definir_chapa` | Liga a chapa metálica na peça ou muda espessura, raio, fator K, compensação e alívios; `planificada` mede e mostra a peça desdobrada |
| `criar_parede_chapa`, `criar_aba`, `criar_bainha`, `dobrar_chapa` | Chapa metálica, geradas do esquema: parede a partir de esboço fechado, aba e bainha numa aresta (ponto sobre ela, de `selecionar`), dobra por linha |
| `fechar_canto`, `aliviar_canto`, `recortar_chapa` | Chapa metálica: canto entre duas abas, alívio no vértice e recorte que acompanha a dobra |
| `criar_membro`, `criar_placa_extremidade`, `criar_reforco` | Estrutural, geradas do esquema: perfis sobre as retas de um esboço ou de referência, com tratamento de canto; placa na ponta; reforço no encontro de dois membros |
| `lista_de_corte` | Estrutural: um item por perfil, comprimento e corte de ponta iguais, com quantidade, barras, material, ângulo de cada ponta e comprimento total |
| `nova_montagem`, `inserir_componente` | Montagem ao lado da peça; componentes são peças `.fkp` da pasta (grave com `salvar_peca`), e o primeiro entra fixo |
| `restringir`, `mover_componente` | Coincidente, contato, distância, ângulo, paralela e perpendicular entre faces (ponto sobre elas no mundo), planos ou eixos da origem da peça; mover reaplica as restrições |
| `ver_montagem`, `lista_de_pecas` | Posição, graus de liberdade, volume e caixa de cada componente e do conjunto; lista de peças por nível |
| `salvar_montagem` | Grava `.fka`, que o aplicativo abre com as restrições, ou `.fkx` (componentes e posições) |
| `abrir_montagem` | Reabre um `.fka` da raiz da pasta, com restrições, juntas e acoplamentos |
| `criar_junta`, `limitar_junta`, `mover_junta` | Junta com movimento, faixa de cada grau e posição; o limite segura, e a resposta traz o valor pedido e o alcançado |
| `acoplar_juntas` | Engrenagem, pinhão e cremalheira ou cabo entre duas juntas |
| `conferir_interferencia` | Volume comum entre as peças, parado ou ao longo de uma junta |
| `criar_prendedores` | Parafusos ou rebites da biblioteca nos furos da montagem, com arruelas e porca, no comprimento da norma. Com o `id` de um conjunto que existe, troca só o que veio no pedido |
| `verificar_prendedores` | Força em cada prendedor pelo equilíbrio da montagem e se ele e as chapas aguentam, com a conta, a fonte e o menor tamanho que passa. O que não tem dado sai como não verificado |
| `quatro_barras` | Mecanismo de 4 barras (plano ou com eixos cruzados) ou de 5 com 2 motores: `estudar` dá estatística, propostas e curvas; `criar` gera as peças e a montagem com as juntas |
| `simular_pessoa` | Uma pessoa segue um roteiro na montagem (andar, subir, abrir a porta, apoiar, agachar, ajoelhar, descer): confere choque, folga, alcance, equilíbrio e postura em três corpos, guarda a animação e grava uma página HTML |
| `colorir` | Cor da peça, de um item ou de um componente |
| `ver_publicacoes`, `vincular`, `atualizar_vinculos` | Valor publicado por uma peça e seguido por outra ou pela montagem. Gravar numa peça pede `sobrescrever` |
| `salvar_recurso`, `ver_recursos`, `inserir_recurso`, `atualizar_recurso` | Recurso de usuário: comandos guardados num `.fku` com entradas e parâmetros publicados, postos em outras peças e refeitos quando a definição muda |
| `roteiro` | Sequência de comandos com parâmetros, repetição e condição ([formato](../formatos/roteiro.md)); `simular` mostra antes o que sairia |
| `criar_transicao`, `varrer` | Geradas do esquema: sólido por seções e perfil ao longo de uma curva |
| `listar_comandos` | Descoberta: filtra as ferramentas por palavra e diz o que ainda não passa pelo servidor (came, trajetória e subconjuntos, comandos avançados de chapa, solda e regras de canto do estrutural) |

Os campos seguem o [formato da árvore](../formatos/arvore.md), e as respostas seguem o
[contrato JSON](../formatos/api-json.md).

## Recursos

| Endereço | Conteúdo |
|---|---|
| `fenkra://arvore` | A peça em edição, em `.fkx` |
| `fenkra://relatorio` | Status de cada item, medidas e a última comparação |
| `fenkra://comandos` | A sequência de comandos da sessão |

## O que fica na pasta

Cada sessão guarda seus comandos em `comandos/sessao-NNN.jsonl`, e a sessão seguinte usa o próximo número. Esse
arquivo é o artefato: a conversa com o modelo muda, a sequência não. Os comandos da montagem entram nele também,
e `desfazer` volta peça e montagem juntas. Para refazer a peça sem agente:

```bash
fenkra-cli --pasta projeto reproduzir comandos/sessao-001.jsonl --saida peca.fkx
```

## Segurança

- Sem execução de código: as ferramentas são uma lista fixa, e nenhuma aceita script, macro ou comando do sistema.
- Sem acesso fora da pasta, inclusive por ligação simbólica ou junção.
- Um STEP é lido num processo separado: se ele derrubar o leitor, a sessão continua.
- A peça montada pelo agente é calculada no processo do servidor. Uma falha grave do kernel nesse ponto encerra o
  servidor, mas o registro já gravado permite refazer a peça.

## Versões do protocolo

Atende clientes com aperto de mão `initialize` (2024-11-05 a 2025-11-25) e pedidos com versão própria em `_meta`
(2026-07-28), incluindo `server/discover`. O estado da peça vive no processo do servidor, um por cliente.

## O que esperar

Peças prismáticas com furos, bolsos e filetes são o caso bom, e também suporte de chapa, quadro de perfis e
montagem de poucas peças com restrições de posição. Peça orgânica, montagem grande ou mecanismo não é. O teste
automático reconstrói as peças com um agente de roteiro, não com um modelo: ele prova que as ferramentas bastam, não
que um modelo específico dê conta.
