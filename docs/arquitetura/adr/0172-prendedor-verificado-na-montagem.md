# ADR 0172: o prendedor da montagem entra na conta

- **Situação:** aceita
- **Data:** 2026-12-26
- **Itens:** B678 (com B626, B628 e B675)

## Contexto

O programa já punha parafusos e rebites com as medidas da norma e já tinha as fórmulas da ligação parafusada e da
junta rebitada. As duas coisas não se falavam: para saber se a união aguenta, era preciso calcular a força fora do
programa e digitar de novo diâmetro, espessura, borda e quantidade.

## Decisão

1. **A força sai do equilíbrio da montagem.** Na conta, os prendedores do conjunto dão lugar a uma junta rígida entre
   as peças que eles unem. A reação dela é a força da união, no repouso, em cada instante do movimento, nas pancadas e
   nos fins de curso. É o mesmo motor de `simular_mecanismo` e de `tensao_no_mecanismo`.
2. **Força que não é única não vira número aprovado.** Se a carga chega ao apoio por mais de um caminho, a parte de
   cada um depende da rigidez das peças. O resultado é "não verificada", com o motivo. A saída é soltar a restrição que
   sobra ou dar a carga com `so_carga`.
3. **Divisão elástica pelas posições reais.** Corte direto igual, torção por `M·r/Σr²` e tração do momento pela
   distância ao centro do grupo. A soma das forças nos prendedores tem de dar a força da união.
4. **As medidas vêm do modelo.** Diâmetro, passo, classe, porca e arruelas vêm da biblioteca; espessura de cada chapa,
   furo, borda e distância ao vizinho são medidos nas peças com raios. O pedido só completa o que não está lá: classe
   que a família não traz, liga do rebite, aperto e atrito.
5. **Uma fórmula, um lugar.** Aço usa `st_ligacoes` (NBR 8800) e rebite usa `st_rebites` (T.O. 1-1A-9). A conta do
   esmagamento foi separada em `st_rebites` para servir também ao parafuso em chapa de alumínio.
6. **Falta de dado nunca passa.** Cada verificação que não fecha deixa o prendedor como "não verificada", com o motivo
   e o que informar. Reprovada em outra conta continua reprovada.
7. **Uma porta só.** `prendedores_conta::analisar` serve à caixa do conjunto, ao comando `verificar_prendedores` e ao
   servidor MCP. `verificar_rebites`, para a junta que não está desenhada, continua como era.
8. **Sugestão conferida.** O tamanho sugerido passou pela mesma conta, com o furo da norma para ele. O furo vem junto:
   trocar o parafuso não refaz a peça, e parafuso fino em furo largo aparece como "não verificada" até o furo mudar.

## Conferência

- `prendedores_tests.rs`: quatro parafusos com corte excêntrico e com momento contra a conta à mão, peça pendurada por
  dois parafusos, troca de tamanho, dado que falta, dois caminhos de carga, rebite, movimento e pancada, e soma das
  forças igual à resultante.
- `crates/fenkra-cli/tests/prendedores.rs`: o mesmo caso pela sessão, com gravação e reabertura.

## Limites

- Pré-dimensionamento: quem aprova é o engenheiro.
- O efeito de alavanca (chapa fina que se abre perto do parafuso) não está na conta: sai um aviso quando há tração.
- Rosca aberta na própria peça: o arrancamento dos fios não é calculado, e a tração fica como não verificada.
- Parafuso que serve de eixo de uma junta trabalha como pino: não é verificado aqui.
- Fadiga, corrosão, temperatura e o efeito do aperto na tração do parafuso ficam fora.
- O peso dos próprios prendedores fica fora da força.
- Os prendedores de um conjunto são paralelos. Numa linha só, eles não seguram momento em torno dela.
- Nas chapas de aço inox vale a mesma expressão de contato da NBR 8800, com a ruptura do inox.
- Na pancada, a força usa a rigidez da peça atingida e as outras como rígidas, o que dá força maior que a real.
