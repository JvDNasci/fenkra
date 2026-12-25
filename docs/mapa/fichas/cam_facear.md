# Faceamento
comando: cam_facear
conferida: campos=da39a3 motor=340e11 textos=e62920
decisoes: 0114

## Para que serve
Alisar o topo do bloco até a altura da peça.

## Como pensar
Não pede seleção: tira a sobra de cima em faixas, com a maior fresa de topo da biblioteca. Costuma ser a primeira operação. O G-code ainda não foi testado em máquina: não leve para a máquina antes de testar; primeiro rode sem material.

## Passos
1. Deixe sobra em cima na Preparação. 2. Clique em Faceamento. 3. Escolha a direção das faixas, a mais comprida do bloco. 4. Calcule e simule.

## Quando dá errado
"Não há material acima do plano para facear": aumente a sobra em Z. "A operação desce … mm e a ferramenta só corta … mm": use fresa com corte mais comprido.
