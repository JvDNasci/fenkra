# ADR 0129: leitura do resultado e relatório da simulação

Data: 2026-12-25. Estado: proposta (B193).

## Decisão

1. **Alvos do fator** (mínimo e máximo) ficam gravados no estudo (`Estudo::alvo`). Sem escolha, a tela sugere 1,5 e
   3, que não vêm de norma. Eles também são as pontas da legenda do fator.
2. **Faixa da legenda** de tensão e deslocamento é da sessão, não do arquivo: muda a cor, não o resultado.
3. **Ponto de leitura**: o valor é interpolado no triângulo mais perto do clique (`fenkra_simulacao::leitura`). O
   lugar clicado fica guardado, e a conta com outra malha lê o mesmo lugar. A reta entre os dois últimos pontos
   falha onde sai da superfície, em vez de inventar valor.
4. **Relatório** é uma página HTML única, sem script e sem nada de fora. As figuras são desenhadas em memória a partir
   do resultado, sem depender da janela. Só sai com o resultado em dia e leva a identidade do modelo e os avisos.

## Limites

- Leitura só na superfície: a tensão por dentro da peça não é mostrada.
- Os pontos de leitura não são gravados no arquivo da peça.
- A figura do relatório é sempre a isométrica, sem deformar.
