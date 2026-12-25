# ADR 0123: corte 3D da vista com tampa calculada na CPU

Data: 25/12. Item: B611.

## Decisão

O corte 3D é só de vista. O sombreador descarta o lado cortado (mecanismo que a casca, o esboço e as
análises já usavam) e a face cortada é desenhada com triângulos e linhas calculados na CPU a partir
da malha: interseção dos triângulos com o plano e varredura par-ímpar (preenchimento e hachura).

## Por que não estêncil

O estêncil pede trocar o formato de profundidade e todos os pipelines, e não dá a geometria da
seção. Com a seção calculada há área, hachura por peça, régua na face cortada e teste numérico.

## Consequências

- Corpo aberto (superfície) é cortado, mas não ganha tampa.
- A seção tem a precisão da malha de exibição, não a do B-Rep.
- Peça que não corta é marcada no vértice (rugosidade + 2, vermelho da linha + 2).
- A régua do corte não vira medida associativa na árvore.
- O corte é gravado no ponto de vista (`NamedView::corte`), com padrão vazio em arquivo antigo.
