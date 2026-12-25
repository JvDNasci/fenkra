# Juntar
comando: op_juntar
conferida: campos=15edc7 motor=01685c textos=1c984e

## Para que serve
Costurar superfícies que se tocam numa só, ou ligar curvas pelas pontas.

## Como pensar
Só costura onde as bordas se encontram dentro da tolerância; não estica nada. Uma pele sem nenhuma borda livre está fechada e pode virar sólido com Fechar.

## Passos
1. Escolha as superfícies (ou só curvas). 2. Confira no painel: domínios, bordas livres e maior folga. 3. Ajuste a tolerância só se a folga for pequena e conhecida.

## Quando dá errado
Mais de um domínio: sobrou folga maior que a tolerância. Aumentar a tolerância para esconder folga grande gera sólido ruim depois: corrija a superfície, com Extrapolar ou Aparar.
