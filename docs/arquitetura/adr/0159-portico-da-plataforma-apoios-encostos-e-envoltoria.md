# ADR 0159: pórtico da plataforma, com apoios pelos pés, ligação por encosto e envoltória (B627)

Data: 2026-12-26. Estado: aceita. Item: B627. Completa os ADR 0116 e 0125.

## Contexto

No primeiro projeto real (plataforma com escada e guarda-corpo, NR-12) a análise dizia só "estrutura instável",
apoiava apenas os nós do ponto mais baixo (uma chapa 12,7 mm abaixo tomava o apoio dos pilares) e não tinha
como pôr guarda-corpo e escada na conta.

## Decisão

1. **A recusa diz o nome.** Barras sem caminho até um apoio são listadas por membro e linha. Com tudo ligado, a
   fatoração devolve o movimento livre e a mensagem cita o nó, os membros dele e a direção. A matriz é fatorada
   sem troca de linhas e a coluna sem rigidez é comparada com a diagonal dela mesma.
2. **Apoio automático pelos pés**: placa de base, ponta de baixo livre de membro quase vertical e ponta mais baixa
   de membro inclinado. Não é pé quem encosta em outro membro nem o que é guarda-corpo. Sem nenhum pé, vale a regra
   antiga (nós mais baixos). Apoios dados no pedido mandam. A resposta lista os adotados.
3. **Ligação por encosto só para quem é pedido** (`escada`, `guarda`): a ponta (ou os 300 mm finais) que toca a
   caixa da seção de outro membro ganha um trecho rígido curto (seção dela, dez vezes mais rígida), com a
   excentricidade real. O que não toca fica solto e é dito. Quem não pede os campos tem o mesmo modelo de antes.
4. **Uma matriz, muitas cargas**: cada combinação só substitui. A busca de perfil troca a seção no modelo montado,
   sem recalcular a peça.
5. **Envoltória**: permanente + sobrecarga; mais uma combinação por linha de travessão e sentido (distribuída e, por
   nó, concentrada), por degrau e por sentido horizontal da plataforma. Todas as variáveis entram juntas, sem fator de
   redução. Cada barra diz a combinação que manda.
6. **Valor de norma não é palpite.** A NR-12 (Anexo III, 5 a e 7 a) não dá carga: os campos são obrigatórios e 0
   quer dizer não aplicar. A NR-18 (18.9.4.2) é citada como referência de obra, não como padrão.

## Consequências

- Barra de seção que a verificação não cobre (barra chata de degrau, rodapé, longarina) entra na análise e sai como
  "não verificada", e a resposta deixa de dizer que atende. Antes a análise inteira era recusada.
- O nó rígido no encosto não vê a parede do tubo nem a solda: isso é de `verificar_soldas`.
- A janela do pórtico ganha "Apoiar os pés"; as cargas novas, por enquanto, são só da linha de comando e do MCP.
- O resultado é pré-dimensionamento: quem aprova é o engenheiro, e isso vai escrito na saída.
