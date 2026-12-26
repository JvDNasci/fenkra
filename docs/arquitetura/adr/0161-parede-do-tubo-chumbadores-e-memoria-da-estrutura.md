# 0161. Parede do tubo, chumbadores e estrutura sem recálculo na conferência

Data: 26/12/2026. Item B631. Complementa o ADR 0125.

## Contexto

Na plataforma de 164 sólidos, `verificar_soldas` levava 825 s e `lista_de_corte` 329 s, e a maior parte
das ligações saía não verificada. Causas vistas na leitura: a peça era calculada inteira três vezes por
conferência (cordões, membros, estado dos comandos) e mais uma por comando cortado; cada ponto
"dentro da peça" era uma distância exata do kernel.

## Decisão

- O cache do cálculo guarda os membros e os cordões de cada comando (`registrar_estrutura`, ligado
  pela sessão do `fenkra-cli`) e semeia a memória da estrutura (`st_memoria`). Sem registro, um
  cálculo só preenche membros, cordões e avisos.
- Ponto dentro da peça pela malha do sólido (`st_no_solido`).
- Barra soldada de lado numa única parceira, sem apoio nem terceira barra no nó: o cordão leva a
  força da ponta.
- Parede do tubo (`st_parede_tubo`), só dentro dos limites da fórmula: β até 0,85 no tubo quadrado ou
  retangular (acima disso pode reprovar, nunca aprova), chapa atravessada, tubo redondo em redondo.
  A soma das três solicitações é linear.
- Ligações (`st_verifica_ligacao`): o esforço do pórtico na ponta entra no plano da ligação no lugar
  do digitado.

## Não é calculado

Arrancamento e ancoragem no concreto; efeito de alavanca; flexão da chapa de base só sob arranque;
parede lateral do tubo (β acima de 0,85); chapa ao longo do tubo; filete abaixo de 60° (redução da
raiz); barra que não entra no pórtico.

## Consequências

Cálculo com registro faz um pouco mais de trabalho por comando estrutural. A resposta traz
`tempos_s` por etapa. Quem aprova é o engenheiro.
