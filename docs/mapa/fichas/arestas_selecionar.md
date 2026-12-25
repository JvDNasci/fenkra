# Filete
comando: arestas_selecionar
conferida: campos=9fd8e6 motor=e0f7fe textos=c75238

## Para que serve
Arredondar quinas, para tirar canto vivo, aliviar tensão ou dar acabamento.

## Como pensar
Uma esfera de raio fixo rola encostada nas duas faces da aresta. O raio precisa caber nas faces vizinhas. Deixe os filetes para o fim da árvore: eles dependem de arestas que outros comandos ainda podem mudar.

## Passos
1. Clique nas arestas, ou numa face para pegar todas as dela. 2. Digite o raio. 3. Troque o modo se precisar: variável, assimétrico, face-face ou completo. Propagação tangente segue as arestas suaves.

## Quando dá errado
"Filete não cabe": a mensagem diz o maior raio que funciona. Aresta perdida depois de uma mudança: escolha de novo na lista. Assimétrico pede aresta reta entre faces planas.
