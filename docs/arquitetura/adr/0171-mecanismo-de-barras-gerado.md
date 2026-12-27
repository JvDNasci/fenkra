# ADR 0171: mecanismo de barras, da estatística às peças

- **Situação:** aceita
- **Data:** 2026-12-26
- **Itens:** B674

## Contexto

Quem precisa de uma alavanca de quatro barras sabe o que quer da saída (quanto ela balança, com que rapidez volta),
mas não sabe as medidas. Depois de achar as medidas ainda falta desenhar olhais, furos e pinos, pôr cada barra numa
camada e ligar as juntas, para só então simular força e tensão.

## Decisão

1. **Sorteio com estatística, e não só fórmula fechada.** Milhares de proporções são sorteadas e medidas na volta
   inteira; as melhores são refinadas. A mesma conta serve ao mecanismo plano e ao de eixos cruzados, e mostra quão
   raro é o que a pessoa pediu. Três pares de ângulos saem exatos pela equação de Freudenstein.
2. **Um gerador só.** `barras4_pecas::criar` devolve as peças e a montagem. O painel e o comando `quatro_barras` usam o
   mesmo; quem chama decide onde gravar.
3. **Peças comuns.** Cada barra é uma árvore com parâmetros (`comprimento`, `largura`, `pino`...), sem item especial.
4. **Montagem isostática.** Quatro revoluções paralelas travam o plano três vezes a mais do que é preciso, e a divisão
   da força entre os olhais deixaria de ser única. As juntas são revolução no motor e na saída, cilíndrica entre
   manivela e acoplador e esférica entre acoplador e balancim. Com cinco barras, a ponta comum é esférica e uma junta é
   cilíndrica. Com eixos cruzados, duas revoluções e duas rótulas.
5. **Nada se atravessa por construção.** No plano, uma camada por barra e pinos que só ocupam a camada da barra e a
   vizinha; a base é um "C" com a coluna fora do alcance. Com eixos cruzados, os lados dos pinos e o caminho da base
   saem de uma conferência de distâncias em toda a volta.
6. **Furo e pino redondos**, com a junta no eixo do furo: é onde o cálculo de tensão aplica a reação.

## Conferência

- `barras4_pecas_tests.rs`: graus de liberdade, saída contra a fórmula de 15 em 15 graus (plano e eixos a 90°), cinco
  barras, coluna livre e distância entre segmentos.
- `crates/fenkra-cli/tests/quatro_barras.rs`: peças editáveis, montagem resolvida, giro e velocidade da saída contra a
  fórmula, torque do motor contra o balanço de potência e varredura da volta sem interferência.

## Limites

- Pinos lisos, sem cabeça nem trava. O olhal da rótula tem furo cilíndrico, simplificado.
- O acoplador com duas rótulas pode girar em torno dele mesmo: é um grau de liberdade que não muda a saída.
- Mudar o comprimento dentro da peça não refaz a base nem a posição das outras: crie de novo com as medidas novas.
- O de cinco barras é só plano.
- O menor ângulo de transmissão de 40° é o padrão do programa, no limite do que a literatura consultada aceita
  (desvio de 40° a 50° em relação a 90°). A pessoa muda no pedido.
