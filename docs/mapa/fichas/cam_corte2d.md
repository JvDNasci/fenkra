# Corte 2D
comando: cam_corte2d
conferida: campos=da39a3 motor=340e11 textos=dbbd2a
decisoes: 0114

## Para que serve
Cortar chapa plana com laser ou plasma.

## Como pensar
Segue o contorno e os recortes da face, afastado metade da largura do corte. Se ainda não há operação, a máquina troca sozinha para uma de corte; se já há, troque na Preparação. Fresa e feixe não se misturam no mesmo programa. O G-code ainda não foi testado em máquina: não leve para a máquina antes de testar; primeiro rode sem material.

## Passos
1. Clique na face da chapa. 2. Clique em Corte 2D. 3. Confira a largura do corte e o avanço. 4. Calcule e simule.

## Quando dá errado
"A ferramenta não é desta máquina": há fresa e feixe na mesma lista; separe os trabalhos. "não cabe por dentro do contorno": recorte menor que a largura do corte.
