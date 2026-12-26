# Engenharia reversa
comando: reversa
irmaos: importar_arquivo, malha_reparar, malha_decimar
decisoes: 0136

## Para que serve
Tirar planos, cilindros, cones, esferas e seções de uma peça medida.
Transformar região orgânica em superfície NURBS com desvio medido.

## Como pensar
A medida tem ruído. Cada região é um grupo de triângulos ou pontos da mesma superfície, e a forma ajustada erra um pouco: o desvio máximo diz quanto. O que sai é geometria comum, que não segue mais a malha.

## Passos
1. Importe a nuvem ou a malha. 2. Limpe a nuvem, se houver pontos soltos. 3. Alinhe, se ela estiver fora de lugar. 4. Separe em regiões e clique em uma. 5. Confira o raio e o desvio e crie a superfície ou a referência. 6. Para o contorno, corte por um plano e crie o esboço.

## Quando dá errado
Tudo virou uma região só: diminua o ângulo ou use a diferença de curvatura. Regiões demais: aumente o ângulo ou reduza a nuvem. Raio com aviso de arco curto: meça mais da volta. O encaixe parou longe: use os três pares de pontos antes.
