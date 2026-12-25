# ADR 0110: booleana em vários fios e ferramenta por sólido

- Status: aceita
- Data: 24/12/2026

## Contexto

A booleana geral do OpenCASCADE rodava num fio só e dominava o tempo das peças de face curva. Além
disso, um padrão com cópias sobrepostas entrava na booleana como um composto. O OpenCASCADE exige que
cada argumento não cruze a si mesmo: nesse caso o corte não removia nada e o resultado ainda saía
válido.

## Decisão

- `boolean` e `boolean_t` passam por `rodar_booleana`, com `SetRunParallel` ligado por padrão.
- O pool é o do malhador, com o mesmo teto de fios. A booleana entra pela mesma trava, porque o pool
  não muda de tamanho com tarefa ativa.
- `comum_medida` continua em um fio: a análise de interferência já roda várias ao mesmo tempo.
- Composto só de sólidos entra com uma ferramenta por sólido.

## Medição

PC de 16 processadores lógicos, 8 fios, com outras compilações rodando. Volume igual nos dois modos.

| Caso | 1 fio | 8 fios |
|---|---|---|
| União de cascas de spline | 34,8 s | 5,8 s |
| Corte entre cascas de spline | 33,8 s | 6,0 s |
| Chapa com 400 furos | 0,68 s | 0,39 s |
| Nervura em asa enflechada, dobrada | 464,7 s | 208,7 s |
| Nervura reta, dobrada (costura própria) | 9,5 s | 9,5 s |

## Consequências

- `tests/booleana_paralela.rs` exige a mesma ordem de faces e arestas nos dois modos, em repetição e
  com booleanas concorrentes: a nomeação das faces depende dessa ordem.
- `definir_booleana_paralela(false)` volta ao modo antigo, para diagnóstico.
- O erro de volume de −4,09 % da aba na asa enflechada não muda: é da geometria, não dos fios.
- Mudar o número de fios nas preferências espera a booleana em andamento terminar.
