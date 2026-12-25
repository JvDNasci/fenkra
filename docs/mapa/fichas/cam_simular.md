# Simular
comando: cam_simular
conferida: campos=da39a3 motor=da39a3 textos=42cca4
decisoes: 0114

## Para que serve
Ver a ferramenta tirando material antes de cortar de verdade.

## Como pensar
O programa escreve o G-code, lê de volta e simula o que leu. Batida aparece em vermelho na linha do tempo. No fim, compara a peça usinada com a modelada: o que sobrou e o que cortou demais. Não conhece garras, morsa nem o corpo da máquina, e o tempo mostrado é menor que o real. O G-code ainda não foi testado em máquina: não leve para a máquina antes de testar; primeiro rode sem material.

## Passos
1. Crie as operações. 2. Clique em Simular; o cálculo começa sozinho. 3. Arraste a linha do tempo. 4. Confira o resultado em cores.

## Quando dá errado
"Cortou demais": o corte entrou na peça; reveja lado, fundo ou ferramenta. "O cabo da ferramenta bate no material" ou "O porta-ferramenta bate no material": use ferramenta mais comprida. Nada acontece: falta operação ligada.
