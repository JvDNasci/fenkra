# ADR 0124: cópias do sketch derivadas do original e domínio no lugar do sketch (B613, B578)

Data: 2026-12-25. Estado: aceita. Itens: B613, B578.

## Contexto

O sketch não repetia geometria: seis furos eram seis círculos soltos. Também não havia como entregar a um
comando só parte de um sketch, que era sempre lido por inteiro.

## Decisão

1. **A cópia do padrão não é incógnita do solver.** Os pontos dela são função dos pontos do original, da
   quantidade e do centro ou da direção. O padrão não acrescenta graus de liberdade nem equações, e mudar a
   quantidade só cria ou retira cópias. Cota, arraste ou fixação feitos numa cópia chegam ao original.
2. **As cópias são curvas comuns no arquivo**, com ids próprios: perfis, cotas e comandos já sabem lê-las.
   A quantidade é uma expressão. O recompute calcula com a quantidade do momento; o documento recebe as
   cópias definitivas quando é editado.
3. **A elipse é comandada por dois eixos de construção.** Cotar o comprimento e o ângulo deles cota a
   elipse, sem tipo novo de cota.
4. **O domínio usa o id dele no campo que guarda o sketch do comando** (e no campo da curva, quando serve de
   guia). Nenhum comando ganhou campo. O domínio é uma lista de ids de curva, nunca de coordenadas.
5. **Campos novos só vão para o arquivo quando existem**, então o documento antigo abre e grava igual.

## Consequências

- Ponto de cópia não se funde com outro ponto: a junção inverte os papéis ou vira coincidência.
- Domínio cujas curvas foram todas apagadas continua no arquivo, e o comando que o usa diz o que falta.
- Versão anterior do programa não conhece o id do domínio e mostra a entrada como perdida.
- O formato de árvore aberta do conversor ainda não leva padrões nem domínios; o relatório diz isso.
