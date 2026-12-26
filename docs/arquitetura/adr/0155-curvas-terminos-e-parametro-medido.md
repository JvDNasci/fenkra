# ADR 0155: padrão por curva, término da revolução, substituir face e parâmetro medido

- **Situação:** proposta (escrita sem compilar; os testes rodam na build da leva 3)
- **Data:** 2026-12-26
- **Itens:** B538, B589 e cinco itens da comparação de modelagem ainda sem número

## Contexto

Faltavam comandos que ligam uma forma a outra: repetir ao longo de uma curva, parar o giro numa face, trocar uma
face por uma superfície, montar uma curva de dois esboços e usar um tamanho medido em outro comando.

## Decisão

1. **O padrão por curva prende o original ao começo da curva.** Cada cópia anda, a partir do original, o que a
   curva andou desde o começo. Girar com a curva usa o referencial de menor torção, então a cópia não rodopia onde
   a curva inverte a curvatura.
2. **O término do giro é um campo a mais** (`Revolve.end`), e o ângulo digitado continua guardado. Até a face e até
   a próxima parede são resolvidos no kernel, girando além e cortando no alvo; até o vértice é só um ângulo.
3. **Curva combinada é a interseção de duas extrusões** dos esboços. Com mais de uma solução vale a mais perto do
   ponto guardado, como na curva de interseção.
4. **Pontos de arquivo são copiados para a peça.** O arquivo não vira dependência: mudou, carrega de novo.
5. **Substituir face reaproveita o deslocamento de face.** A face anda até passar do destino e o que sobra é cortado
   por ele, separado para a parte que cresce e a que recua. Por isso vale só para faces planas de um mesmo plano e
   exige que o destino cubra a face.
6. **O parâmetro medido guarda o último número na própria expressão.** O recálculo, a exportação e a linha de
   comando continuam lendo um parâmetro comum. A interface mede depois de cada cálculo e, se o número mudou, pede
   outro.
7. **Círculo tem duas proteções.** Antes de aplicar, o documento compara quem usa o parâmetro (direto, por outro
   parâmetro ou por outra medida) com tudo de que o elemento medido depende, e recusa com o nome do comando. O que
   escapa, como um corte posterior que muda a área medida, para depois de N rodadas sem edição, N sendo o número de
   parâmetros medidos: uma fila de N medidas acerta em N rodadas, e só um círculo ainda muda depois.
8. **Só leitura exata pode ser seguida.** Comprimento de curva, perímetro e distância mínima entre faces saem da
   malha de tela: a peça mudaria com a qualidade de exibição. O valor é arredondado a 0,001 mm (ou mm²) e 0,00001°.

## Consequências e limites

- A análise conta todo comando anterior do mesmo corpo como causa do elemento medido. Pode recusar um caso que
  funcionaria; nunca o contrário por esse motivo.
- Parado por qualquer motivo, o parâmetro fica no último valor e avisa na árvore e na tabela. Com a chapa
  planificada, a linha do tempo recuada ou o cálculo interrompido, ele não é lido.
- A linha de comando e a montagem não medem: usam o último valor gravado pela interface. Mudar pela linha de
  comando um parâmetro medido é recusado.
- A exportação da árvore (versão 1) recusa o padrão por curva e o término da revolução com mensagem, e grava o
  parâmetro medido como número fixo.
