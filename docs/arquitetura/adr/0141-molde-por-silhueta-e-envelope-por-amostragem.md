# ADR 0141 — Molde por silhueta plana; folga e envelope por amostragem

- **Situação:** proposto (falta compilar e validar na tela)
- **Data:** 2026-12-26
- **Itens:** B129, B122

## Contexto

Separar um molde e medir um mecanismo em movimento têm soluções gerais longas: partição em degraus, gavetas,
varredura exata de sólidos. A primeira versão precisa ser simples, conferível à mão e clara sobre o que não faz.

## Decisão

1. **A partição sai da silhueta.** É o contorno onde a peça deixa de olhar para a abertura. O comando Molde só
   corta por plano: se o contorno não é plano, ele pede a altura em vez de escolher uma.
2. **Um comando, dois corpos.** A cavidade fica no coletor de destino e o macho num coletor próprio, criados
   juntos. Assim as metades nunca saem de receitas diferentes.
3. **O volume é a prova.** Bloco = cavidade + macho + peça aumentada. Resíduo relativo acima de 1e-4 é erro, e
   nenhuma metade é gravada. A peça cresce por 1 / (1 - contração), com a contração digitada: o programa não
   traz valor de material.
4. **Inverter troca o sinal da direção e da altura digitada**, por uma função só (`Molde::inverter`), usada pelo
   painel e pelo controle comum.
5. **O curso é amostrado pelo solucionador das juntas**, numa cópia da montagem. Se o mecanismo para antes do
   fim, o painel diz onde.
6. **A folga é medida entre malhas**, com o par de pontos mais próximos. Peças que se atravessam mostram o volume
   comum. O par ligado por junta fica de fora por padrão, porque se toca de propósito.
7. **O envelope é malha, não sólido.** Casca convexa usa o casco de duas posições seguidas, exato em linha
   reta. A casca com reentrância usa a união das posições, para não tapar a reentrância. O erro da amostragem
   aparece ao lado do volume.
8. **O envelope guarda a receita e um retrato** das juntas, restrições e arquivos das peças. Quando o retrato
   muda, o painel avisa; refazer é decisão da pessoa.

## Consequências

- Sem gavetas, degraus de partição, fechamento de furos ou base de molde. A contra-saída vira aviso com a área.
- Entre duas posições medidas nada é conferido: um choque curto pode passar com poucas posições.
- Em faces curvas a folga real pode ser menor que a medida em até duas vezes a precisão da malha.
- A malha do envelope engorda o arquivo da montagem; há limite de triângulos, com mensagem.
- Mudança numa peça dentro de um subconjunto não é percebida pelo retrato, só mudança no arquivo dele.
