# ADR 0121: compósitos: laminado guardado na peça, cálculo em crate próprio e fibra por rede de fios

Data: 2026-12-25. Estado: aceita. Itens: B622, com a parte simples de B137, B199 e B200.

## Contexto

Uma peça de fibra não é um sólido com espessura: é uma lista de camadas sobre um molde, cada uma com material,
ângulo e contorno. Quem projeta precisa saber a espessura, a massa e a rigidez de cada região, e a oficina precisa
da ordem de laminação e do corte plano de cada camada.

## Decisão

1. **O laminado é um dado da peça** (`Document::laminado`), e não uma feature da árvore. Ele não muda a geometria e
   lê o molde e os sketches por referência. O campo é opcional: arquivo antigo abre igual.
2. **Cálculo em `fenkra-laminado`**, sem interface e sem kernel. Entra a malha do molde com as normais exatas do
   kernel; saem zonas, massa, rigidez, moldes planos e o livro.
3. **Zona é o conjunto de camadas que passa por um ponto.** Os contornos recortam os triângulos do molde na direção
   normal ao plano do sketch. Área e massa saem da soma dos pedaços, e não do sólido.
4. **Rigidez pela teoria clássica dos laminados** (A, B e D), com tensão por camada, Tsai-Wu e tensão máxima.
   Resistência sem dado vale zero, e então não há fator de segurança: melhor vazio que inventado.
5. **Fibra pelo modelo de rede.** Dois fios saem do ponto de começo e andam retos sobre a superfície; cada nó
   seguinte fica a um passo dos dois vizinhos. O ângulo que falta para 90° em cada célula é o cisalhamento, e o corte
   plano é o contorno levado à rede aberta.
6. **O sólido usa o engrosso de superfície que já existe**, com as camadas que cobrem o molde inteiro. Os degraus dos
   reforços ficam fora.
7. **O resultado não é gravado.** Refaz-se sozinho, em fio próprio e cancelável, quando a peça ou o laminado muda.

## Consequências

- A espessura das zonas vale na direção da normal do molde. A massa ignora a rampa na borda dos reforços e a sobra
  do corte.
- A rede de fios não conhece atrito, prensa nem a ordem em que se assenta. Na camada unidirecional é só uma primeira
  ideia, porque ela não gira como um tecido.
- A conferência de carga vale para um trecho plano e fino, longe de furos e bordas. Não há delaminação, cisalhamento
  entre camadas, flambagem nem calor da cura.
- O molde que dá a volta completa não tem corte plano: a pessoa divide a superfície.
- Fica para depois: exportar o laminado para um programa de elementos finitos (parte do B200), corte de alívio
  automático na camada que passa do limite (B199) e degraus dos reforços no sólido.
- É estimativa, e a tela diz isso. Não substitui a análise, os ensaios e a responsabilidade de um engenheiro.
