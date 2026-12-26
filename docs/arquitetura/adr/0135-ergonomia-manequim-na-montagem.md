# ADR 0135: ergonomia: manequim gravado na montagem, juntas com limites e notas por tabelas publicadas

Data: 2026-12-26. Estado: aceita. Itens: B152, B178, B208, B209.

## Contexto

Quem projeta um posto de trabalho precisa saber se a pessoa alcança, cabe e trabalha sem se torcer. Isso depende
do tamanho da pessoa, da posição das peças e do tempo em cada postura. Os métodos de triagem são públicos, mas uma
tabela lembrada errado dá uma nota errada com cara de certa.

## Decisão

1. **O manequim é um dado da montagem** (`Assembly::manequins`), e não uma peça. Não entra na lista de peças, na
   massa nem nas restrições. O campo é opcional: arquivo antigo abre igual.
2. **28 juntas em ângulo**, com limites da amplitude medida em adultos. O esqueleto é conta direta; a malha é só
   figura, feita de anéis em volta dos ossos. Todo limite e toda faixa de cor pode ser trocado no manequim.
3. **O alcance é resolvido por mínimos quadrados amortecidos** nas quatro juntas do braço e, se a pessoa quiser, nas
   três do tronco. Quando não chega, o programa diz quantos milímetros faltam, em vez de esticar o braço.
4. **A mão presa guarda o ponto nas coordenadas da peça.** Mover a peça leva a mão. Só mudança refaz a conta: abrir
   um arquivo não mexe nele.
5. **RULA, REBA, OWAS e NIOSH saem de tabelas lidas em fonte pública**, registradas em `procedencia.md`. Os pontos
   parciais aparecem, para a pessoa refazer a conta à mão.
6. **O índice de conforto é conta do Fenkra**, e a tela diz isso. As cores usam as divisões de ângulo dos métodos,
   mas a escolha do que é verde, amarelo e vermelho é nossa.
7. **A bancada divide a montagem com a bancada Montagem.** `ergonomia_ui::na_montagem` diz quais bancadas trabalham
   sobre ela, no lugar da comparação com uma só.
8. **O relatório é uma página HTML sem internet**, com campos em branco para o profissional.

## Consequências

- As medidas sugeridas são de militares dos Estados Unidos. Não representam os trabalhadores brasileiros: a tela, a
  página e as medidas editáveis dizem e resolvem isso.
- O corpo não colide com as peças, não pesa e não tem equilíbrio.
- O piso é o plano Z = 0 do lugar do manequim. Montagem com outro eixo para cima precisa ser girada.
- Entre dois instantes, os ângulos andam em linha reta. A mão não segue a peça na reprodução, e a caminhada é figura.
- Fica para depois: cone de visão, seguir os passos das instruções de montagem, vídeo e tabelas de outros públicos.
- É triagem de projeto. Não substitui laudo nem análise ergonômica feita por profissional habilitado.
