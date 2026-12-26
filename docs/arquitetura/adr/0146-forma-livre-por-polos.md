# ADR 0146: forma livre por polos

- Situação: aceita (B154)

## Contexto

A forma livre por gaiola (subdivisão) serve para modelar volume à mão. Faltava o controle direto da
curva e da superfície NURBS: mover um polo, dar peso a ele, escolher o grau e acrescentar polos.

## Decisão

1. **O documento guarda polos, grau, pesos e nós**, nunca a forma pronta. Os polos são pontos de
   referência comuns (`PointRef`): podem ser fixos ou seguir outra geometria.
2. **A curva reaproveita a spline pelo polígono de controle**, com um controle opcional. Sem ele, o
   arquivo e a forma são os de sempre.
3. **A superfície é um tipo novo** (`SurfPolos`), com a grade de polos na ordem u por fora, v por dentro.
4. **Nós vazios querem dizer nós uniformes presos nas pontas.** Só "Inserir polo" grava nós, porque
   inserir sem mudar a forma cria vãos desiguais.
5. **A conta mora no `fenkra-core`, sem kernel**, e é ela que os testes conferem à mão. O kernel recebe
   os mesmos números e monta a B-spline exata, racional quando os pesos diferem.
6. **Na superfície só se insere fileira inteira**: um polo solto não cabe numa grade NURBS.

## Consequências

- Mudar o grau volta aos nós uniformes e muda a forma; a interface avisa.
- Converter superfície pronta em polos, casar bordas em G0 a G2 e simetria ficam para depois.

## Fontes

- Algoritmos clássicos e públicos: de Boor (avaliação) e Boehm (inserção de nó), reescritos aqui.
- Documentação do OpenCASCADE: `Geom_BSplineSurface`.
