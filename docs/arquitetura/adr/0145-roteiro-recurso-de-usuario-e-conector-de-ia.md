# ADR 0145: Roteiro em JSON, recurso de usuário e conector de IA (B131, B496, B307)

- **Status:** aceita
- **Data:** 2026-12-26
- **Estende:** [ADR 0035](0035-esquema-aberto-de-arvore-parametrica.md) e
  [ADR 0088](0088-chapa-estrutural-e-montagem-pelo-mcp.md)

## Contexto
A sessão por comandos monta peças e montagens sem mouse, mas cada pedido é solto. Faltavam três coisas:
repetir uma sequência com medidas diferentes, guardar um pedaço de peça para usar em outra e deixar um
modelo de linguagem propor comandos a quem não usa um agente externo.

## Decisão

### Recurso de usuário: cópia com vínculo
- O `.fku` guarda um pedaço da árvore aberta, entradas (campos que mudam em cada uso) e parâmetros publicados.
- Inserir **copia** os itens para a árvore, com ids e parâmetros prefixados pelo id da inserção. Nada fica
  escondido num item opaco: a peça abre em qualquer Fenkra que leia a árvore, mesmo sem o `.fku`.
- A peça guarda de onde veio cada cópia. Atualizar só acontece quando pedido, refaz a cópia no mesmo lugar e
  mantém entradas, valores e o que a pessoa mudou nos parâmetros.
- Aresta ou face marcada por ponto no espaço tem de virar entrada: fora da peça de origem, o ponto não
  significa nada.
- O `.fkp` leva a geometria e perde o vínculo, e `salvar` avisa. Quem quer atualizar depois guarda o `.fkx`.

### Roteiro: dados, não uma linguagem nova
- O roteiro é JSON com os comandos que já existem, mais `repetir`, `se`, `definir` e `${expressão}`. A
  expressão é a mesma dos parâmetros. Não há interpretador de código, acesso a rede nem a arquivo: só os
  comandos leem arquivos, e todos passam pela pasta do projeto.
- Tem limite de comandos, de profundidade e de tamanho, então sempre termina.
- É tudo ou nada: se um passo falha, a sessão volta ao que era, e `desfazer` tira o roteiro inteiro de uma
  vez. Arquivo que ele gravou antes de falhar fica no disco, e a mensagem diz quais.

### Conector de IA: desligado, com o envio à vista
- Fica só na linha de comando, com a pessoa no terminal. Não é comando da sessão nem ferramenta do MCP: um
  agente não pode ligá-lo.
- Nasce desligado. O que vai é mostrado inteiro antes, e sai só depois de a pessoa confirmar.
- A resposta tem de ser um roteiro válido. Ela é simulada e gravada para revisão, nunca aplicada sozinha.
- A configuração guarda o **nome** da variável de ambiente que tem a chave, nunca a chave.
- Por ora só fala com um servidor na própria máquina, por HTTP. Endereço remoto pede TLS, e isso pede uma
  dependência nova neste crate: é recusado com essa explicação, em vez de mandar a chave em texto aberto.

## Alternativas
- **Linguagem embutida (Rhai) ou módulos WASM:** mais poder e mais superfície. Os casos pedidos cabem em
  repetição e condição; a decisão pode ser revista se surgir um que não caiba.
- **Recurso como item único da árvore:** esconderia os comandos e exigiria o `.fku` para calcular a peça.

## Consequências
- Tipo novo de comando no esquema da árvore já serve ao roteiro e ao recurso, sem código a mais.
- A interface do aplicativo para os três fica para depois; hoje eles saem pela linha de comando e pelo MCP.
