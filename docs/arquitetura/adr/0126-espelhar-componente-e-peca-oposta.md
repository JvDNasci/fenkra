# ADR 0126 — Espelhar componente: mesmo arquivo quando a simetria permite, peça oposta por link quando não

- **Situação:** proposto (falta compilar e validar na tela)
- **Data:** 2026-12-25
- **Itens:** B615

## Contexto

A posição de um componente é um giro com avanço. Uma reflexão troca a mão direita pela esquerda, e nenhum
giro faz isso. Guardar a posição como reflexão quebraria tudo que supõe um giro: solucionador, juntas,
exportação STEP e lista de peças, que contaria duas peças diferentes de fabricar como iguais.

## Decisão

1. **Peça com plano de simetria usa o mesmo arquivo.** A reflexão do espelho, depois da reflexão da peça
   nela mesma, é um giro. A cópia é a mesma peça e conta junto na lista.
2. **Peça sem simetria ganha um arquivo.** `<nome>_oposta.fkp` guarda os corpos da original por link e os
   reflete no plano YZ. Editar a original muda a oposta na atualização dos links, e ela conta à parte.
3. **O programa propõe, a pessoa decide.** O painel mede a simetria e escolhe; dá para trocar. Usar o mesmo
   arquivo numa peça sem simetria é aceito, com aviso.
4. **Uma oposta por original.** O segundo espelho da mesma peça reaproveita o arquivo, reconhecido pela
   propriedade `oposta_de`.
5. **A cópia segue, não é resolvida.** Ela é um componente fixo, com a posição calculada depois de cada
   solução, como as cópias da repetição.
6. **Simetria só em X, Y e Z da peça**, medida pelo volume comum com a imagem. Plano de simetria inclinado
   não é procurado: a peça cai no caso 2, que também está certo.

## Consequências

- Restrição de outra peça presa na cópia usa a posição da solução anterior: acompanha com um passo de atraso.
- Desfazer tira a cópia da montagem, mas não apaga o arquivo da peça oposta.
- Publicar os corpos grava a peça original, quando eles ainda não eram publicados.
- Subconjunto não é espelhado: cada peça dele pediria a própria decisão.
