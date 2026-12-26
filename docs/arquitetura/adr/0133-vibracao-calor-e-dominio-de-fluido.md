# ADR 0133: vibração, calor, domínio de fluido e caso para o OpenFOAM

Data: 2026-12-26. Estado: aceita (B194, B196, B161, em versão simples).

## Contexto

O cálculo estático (ADR 0116) e o escoamento lento (ADR 0120) já existem, com grade própria e sem programa
externo. Faltavam as frequências da peça, a temperatura e a tensão que ela causa, metas no escoamento e um
caminho para os casos que a nossa conta recusa, como o turbulento.

## Decisão

1. **A mesma grade para tudo.** Vibração e calor usam as células cortadas, a agregação e as fixações do ADR 0116.
   O código novo fica em `modal.rs`, `termica.rs` e `comum.rs`, filhos do módulo do cálculo estático.
2. **Modos por Krylov em blocos com a matriz invertida.** A massa é a consistente. Um deslocamento pequeno soma
   massa à rigidez, e por isso a peça solta também se resolve: os movimentos sem deformação são contados e saem da
   lista. Blocos de quatro acham frequências repetidas. Até 20 modos, para caber na memória.
3. **Calor em regime parado**, com temperatura imposta (por penalidade), calor total e convecção. A equação vai no
   mesmo sistema de blocos 3 × 3, para reusar o precondicionador. Custa memória e poupa um segundo resolvedor.
4. **Tensão térmica em sequência**: a temperatura vira força nos nós do cálculo estático. A tela mostra só von
   Mises, que não muda com a parcela igual em todas as direções; por isso o ajuste de tensão serve sem mudança.
   As cargas do passo 3 não entram nesta versão.
5. **Conferência na tela.** Cinco casos com fórmula fechada entram em "Quanto este cálculo erra?".
6. **O domínio de fluido sai da superfície, não da grade.** A grade diz onde estão as bocas; a borda exata sai dos
   triângulos da peça, e a tampa é feita com ela. O volume soma os triângulos. Superfície aberta é recusada, com
   a contagem de arestas livres.
7. **Meta só responde com resultado sem ressalva.** Fora disso, aparece "sem resposta".
8. **OpenFOAM em processo à parte.** O Fenkra grava os arquivos de entrada e diz se achou o programa. Não o inclui,
   não o instala e não o roda. A sintaxe é a da distribuição OpenCFD, v2212 em diante.

## Consequências

- A montagem da rigidez aparece duas vezes (estática e modal). Juntar as duas fica para depois da frente que
  mexe no cálculo estático, para não brigar no mesmo trecho.
- O caso do OpenFOAM está marcado como Experimental: ele nunca foi rodado por nós.
- Ficam de fora: aquecimento no tempo, radiação, propriedade que muda com a temperatura, carga mecânica junto com a
  térmica, amortecimento, tampa em boca com peça no meio, ler o resultado do OpenFOAM e parar a conta pela meta.
