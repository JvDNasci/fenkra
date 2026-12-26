# ADR 0152: até três planos no corte 3D da vista

- Situação: aceita
- Complementa: ADR 0123

## Contexto

O corte 3D tinha um plano só. Para ver o encontro de duas cavidades, ou mostrar a peça com o canto
aberto, é preciso cortar por dois ou três planos ao mesmo tempo.

## Decisão

1. **Dois modos.** Somados, cada plano tira o seu lado. No quarto de corte some só o que todos os
   planos cortam. O modo é um só para o conjunto.
2. **Três planos no sombreador**, em campos fixos do uniforme, com o mesmo teste nas faces e nas
   linhas. A linha de peça que não corta passa a ter uma posição sentinela, porque um ponto longe do
   primeiro plano podia cair do lado cortado de outro.
3. **Tampa aparada na CPU.** Nos dois modos, a parte que resta de cada tampa é a interseção dela com
   semiespaços. O contorno é cortado e fechado de novo ao longo da linha, e preenchimento, hachura,
   área, régua e seleção usam os mesmos segmentos.
4. **Arquivo.** O primeiro plano fica onde estava. Os outros e o modo entram em campos opcionais, que
   só são gravados quando existem.

## Consequências

- Arquivo antigo abre igual; versão antiga do programa abre o novo e mostra só o primeiro plano.
- A tampa é refeita por plano: arrastar custa proporcional ao número de planos.
- Os cortes automáticos (casca, sketch e análise de superfície) continuam com um plano.
