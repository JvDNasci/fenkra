# Superfície 3D
comando: cam_superficie
irmaos:
decisoes: 0127 0114

## Para que serve
Acabar uma superfície curva com fresa de ponta esférica.

## Como pensar
A ponta redonda passa em faixas paralelas e deixa um risco entre uma e outra. Você escolhe a altura do risco e o programa calcula a distância entre as faixas. A esfera nunca desce além de onde encostaria na peça. Sem face escolhida, faz a peça inteira. O G-code ainda não foi testado em máquina: primeiro rode sem material.

## Passos
1. Clique nas faces curvas, ou em nenhuma para a peça inteira. 2. Clique em Superfície 3D. 3. Escolha a altura de crista e a direção. 4. Calcule, simule e compare.

## Quando dá errado
"A altura de crista precisa ser…": use um valor menor que o raio da ponta. "Nenhuma parte da superfície … está virada para a ferramenta": troque o eixo na preparação. "O programa passaria de … pontos": aumente a crista. Sobra em canto de dentro: a esfera não cabe; use uma menor.
