# Preparação
comando: cam_preparo
conferida: campos=da39a3 motor=340e11 textos=feeb4f
decisoes: 0114

## Para que serve
Dizer de que bloco a peça sai, onde fica o zero e em qual máquina.

## Como pensar
O bloco é a caixa da peça mais as sobras: começa com 5 mm nas laterais, 0 embaixo e 1 mm em cima. O zero é o ponto em que se encosta a ferramenta na máquina; começa no canto do bloco, no topo. O lado escolhido em "Ferramenta vem de" fica para cima. Tudo fica gravado na peça. O G-code ainda não foi testado em máquina: não leve para a máquina antes de testar; primeiro rode sem material.

## Passos
1. Escolha de onde vem a ferramenta. 2. Ajuste as sobras e confira o bloco no 3D. 3. Escolha o zero. 4. Escolha a máquina e confira o curso e a rotação.

## Quando dá errado
"O programa anda … mm em … e a máquina só tem … mm de curso": peça grande demais ou curso mal preenchido. Facear não tira nada: a sobra em cima está em 0.
