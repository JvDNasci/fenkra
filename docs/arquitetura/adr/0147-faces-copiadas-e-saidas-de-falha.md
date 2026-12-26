# ADR 0147 — Faces copiadas com nome próprio e falha que já traz a saída conferida

- **Situação:** proposto (falta compilar e validar na tela)
- **Data:** 2026-12-26
- **Itens:** B494, B500, B568 e defeitos achados no projeto do avião

## Contexto

As faces criadas por padrão e espelho nasciam com papel desconhecido: não serviam de referência na
montagem e não sabiam de qual comando vieram, então perdiam a cor. E um comando que falhava dizia o motivo,
mas a pessoa tinha de descobrir sozinha qual aresta ou opção mudar.

## Decisão

1. **O papel da face copiada guarda a posição da cópia e a face de origem.** Papéis a partir de 2³⁰ são de
   cópia. A posição é a do padrão, não a ordem de criação: pular uma instância não troca o nome das outras.
2. **A cor é calculada, não gravada.** Face copiada sem cor própria usa a do comando copiado. Cor dada ao
   padrão, ao espelho ou à face vence.
3. **A saída é testada no kernel antes de ser oferecida.** "Manter recursos" e "tirar estas arestas" só
   entram na mensagem se o comando funcionar com elas. A janela lê a mensagem e mostra o botão.
4. **O botão muda o campo, não conclui.** O painel continua aberto e a pessoa confirma.
5. **Corte por multi-seções é conferido pelo volume.** Se nada saiu, tenta menos seções e depois paredes
   retas. Só aceita sólido válido e avisa que a forma não é a pedida.

## Consequências

- Referência guardada só por ponto numa face copiada ganha chave no próximo cálculo.
- A busca de arestas culpadas roda um filete por aresta, só depois da falha e até oito arestas.
- Papel numérico grande demais para caber no código da cópia volta a ser desconhecido.
- O corte alternativo pode ter forma um pouco diferente; o aviso fica no comando.
