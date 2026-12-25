# Contorno
comando: cam_contorno
conferida: campos=da39a3 motor=340e11 textos=e20062
decisoes: 0114

## Para que serve
Passar a fresa em volta da peça para dar a forma de fora.

## Como pensar
O caminho fica afastado meia fresa da linha. No lado Automático, passa por fora da peça e por dentro dos recortes. A operação nova começa em "Só o de fora"; para os recortes, mude "Quais contornos". O fundo automático vai até a base da peça e o último passe pode soltá-la: não há pontes de fixação. O G-code ainda não foi testado em máquina: não leve para a máquina antes de testar; primeiro rode sem material.

## Passos
1. Clique na face que tem o contorno, ou nas arestas em volta fechada. 2. Clique em Contorno. 3. Confira ferramenta, passe e avanço. 4. Calcule e simule.

## Quando dá errado
"As arestas escolhidas não fecham um contorno": a mensagem diz onde está a ponta solta. "A ferramenta de … mm não cabe por dentro do contorno": use fresa menor. "O último passe solta a peça do bloco": prenda a peça ou deixe material no fundo.
