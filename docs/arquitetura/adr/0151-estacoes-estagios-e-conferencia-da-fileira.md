# ADR 0151 — Fileira de prendedores: estações, estágios do furo, conferência e grupos

- **Situação:** aceito
- **Data:** 2026-12-25
- **Itens:** B621 (continua o ADR 0122), B582

## Contexto

A fileira do ADR 0122 segue uma guia com passo corrido. Num revestimento, o prendedor precisa cair na mesa da nervura,
a chapa sai do corte com furo piloto, um painel tem várias bordas e o erro de borda costuma estar na peça de trás.

## Decisão

1. **Estágio é propriedade do furo, não da posição.** A fileira guarda final ou piloto, e as peças que fogem disso. O
   piloto não leva escareado. Trocar de estágio reescreve os mesmos furos.
2. **Estação é medida, não digitada.** Para uma peça, a fileira percorre a linha e acha os trechos em que a peça está no
   bloco preso contra a chapa; o meio de cada trecho é obrigatório. Se a peça anda, a estação anda. Também há estação por
   medida, contada do começo da guia.
3. **O passo recomeça em cada estação.** O trecho entre duas se divide em partes iguais, e o passo digitado é o maior
   permitido. A ponta cede quando ficaria a menos de meio passo da estação. Com afastamento, a estação recebe um
   prendedor antes e um depois, e nada entre eles, nem na linha alternada.
4. **Entre duas bordas** a distância é medida em cada lugar da guia, andando sobre a face até a borda oposta. As linhas
   se repartem por igual, então acompanham uma chapa que afina.
5. **Cada guia tem 50 chaves de linha.** Mudar o número de linhas de uma guia não renumera as outras, e as exceções
   guardadas continuam nos mesmos prendedores.
6. **Grupo é regra.** Linha, trecho ou estação recebem pular, trocar ou passo próprio. A exceção de um prendedor vence a
   do grupo. A regra acompanha a mudança de passo, o que uma lista de prendedores marcados não faria.
7. **Borda por peça.** A distância é medida na entrada e na saída de cada peça, e o aviso traz o nome dela.
8. **Colisão e ferramenta são opcionais.** Cada verificação é uma interseção de um cilindro com as peças próximas. Em
   chapa curva o cilindro começa acima da subida da face. Só avisa, com marca cheia vermelha na vista.

## Consequências

- Arquivo antigo abre igual e não é refeito: os campos novos só são escritos quando usados.
- Quantidade com estações vira passo: a conta final pode passar do número digitado.
- Aba curta conta como borda na linha de dobra, porque a medida é na face plana.
- O prendedor continua desenhado com o furo no piloto; a análise de interferência acusa essa sobreposição.
- O custo da conferência cresce com prendedores vezes peças próximas; não foi medido em 500.

## Alternativas descartadas

- **Estação pela origem ou caixa da peça:** erra em perfil L ou Z, em que a mesa não fica sobre a alma.
- **Medir a ferramenta por retas:** uma alma fina paralela ao eixo passaria entre elas.

## Furos de alívio em série (B582)

A série é uma opção do furo flangeado, e não um comando novo: o colar, a prévia e a planificação já existem ali. A regra
guarda proporção, margem e limites; centros e diâmetros são calculados do contorno da face a cada recálculo. Na
planificada, alma e abas coplanares viram uma face só, e a altura medida ali sairia maior. Por isso a conta vale no estado
em que o comando foi feito: no outro, o documento é calculado de novo até o comando. O custo é um cálculo a mais por série.
