# Furação
comando: cam_furar
conferida: campos=da39a3 motor=340e11 textos=cc1993
decisoes: 0114

## Para que serve
Fazer furos com broca.

## Como pensar
Escolhe-se a parede do furo, não a borda. O programa pega a maior broca da biblioteca que cabe; o furo sai com o diâmetro dela. "Quebrar o cavaco" sobe de tempos em tempos: use em furo mais fundo que três diâmetros. O G-code ainda não foi testado em máquina: não leve para a máquina antes de testar; primeiro rode sem material.

## Passos
1. Clique na parede de um furo. 2. Clique em Furação. 3. Use "Todos os furos iguais" para pegar o resto. 4. Calcule e simule.

## Quando dá errado
"O cilindro escolhido não é um furo alinhado com a ferramenta": furo inclinado ou parede de fora. "A ferramenta de … mm não cabe no furo de … mm": troque a broca. Fundo cego sem parede inteira: ligue "Diâmetro cheio até o fundo".
