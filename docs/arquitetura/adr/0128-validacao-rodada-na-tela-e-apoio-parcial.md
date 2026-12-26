# ADR 0128: a validação da simulação roda na tela, com apoio parcial no motor

Data: 2026-12-25. Estado: proposta (B195).

## Contexto

Os casos de resposta conhecida viviam só nos testes (ADR 0116). A pessoa via um número sem saber quanto o cálculo
costuma errar. E a viga biapoiada não cabia: a fixação prende todas as direções e impede o giro do apoio.

## Decisão

1. **Os casos são código do crate** (`fenkra-simulacao/src/validacao.rs`), com fórmula, limite e conta à mão.
2. **O erro mostrado é medido na hora**, no computador da pessoa, pelo mesmo motor. Nada de tabela gravada, que
   envelhece quando o motor muda.
3. **Apoio parcial** (`Interno::com_apoios`): mola só nas direções pedidas. Entra na suíte como plano de simetria
   e apoio simples; ainda não é comando da bancada. `Modelo` e `Resolvedor` não mudam.
4. **Refino automático**: até quatro contas, cada uma com elemento 30 % menor, e para quando a resposta muda
   menos de 5 %. Se o pico só cresce, o painel continua dizendo que é canto vivo.

## Limites

- Limite aceito: 1 % no deslocamento, 2 % na tensão de viga, 5 % no pico do furo.
- Ficam fora, por falta de cálculo próprio na bancada: coluna de Euler, modo de vibração e condução de calor.
