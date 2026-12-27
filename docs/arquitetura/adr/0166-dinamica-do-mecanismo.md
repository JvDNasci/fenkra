# ADR 0166: dinâmica do mecanismo com peso, atrito e contato

- **Situação:** aceita
- **Data:** 2026-12-26
- **Itens:** B673

## Contexto

O estudo de movimento era só geométrico: cada junta seguia uma lei no tempo. Não havia peso, torque, reação de
junta, atrito nem uma peça empurrando a outra. Uma portinhola que fecha pelo próprio peso e levanta a trava não
podia ser testada.

## Decisão

1. **Corpos rígidos com as mesmas equações do solucionador de posição.** As restrições não são escritas de novo:
   a dinâmica usa os resíduos de `solve.rs` e as derivadas deles. Toda restrição e junta que o solucionador
   entende vale na simulação, inclusive engrenagem, parafuso e came.
2. **Passo de velocidade.** A cada passo saem os impulsos que mantêm as juntas fechadas na chegada. A reação é o
   impulso dividido pelo passo. O passo padrão é 0,5 ms.
3. **Batente, contato e atrito são desigualdades** resolvidas por varreduras sucessivas: só empurram, e o atrito
   vai até µ vezes a força normal.
   O empurrão que desfaz o que já entrou uma na outra é separado da velocidade: dois apoios que discordam não criam
   energia. O limite do atrito fica preso enquanto cada varredura se resolve, pelo mesmo motivo.
   Quando um motor manda no movimento, o atrito não muda a velocidade, mas entra no torque do motor.
4. **Contato pela malha de exibição**, com pontos nas arestas dos triângulos e até dez pontos por par. Só os pares
   pedidos são conferidos. A direção do empurrão fica entre as normais das faces que se tocam, e aresta com aresta
   também é conferida: sem isso uma quina empurrava pela face errada.
5. **Apoios sobrando avisam.** O movimento e a soma das reações continuam certos; a divisão entre as juntas
   depende da rigidez e não é dada como certa.
6. **Sem biblioteca externa de física.** A conta é nossa e pequena.

## Conferência

Testes em `dinamica_tests.rs`, com o valor esperado vindo da fórmula: queda livre, pêndulo composto (período,
energia e reação), quatro barras (velocidade, torque e critério de Grashof), três barras, biela-manivela,
came (curso e torque), engrenagem, parafuso, batente, rampa com atrito, quique, lingueta na rampa e porta com dobradiça em cunha.

## Limites

- Peças rígidas, sem folga de fabricação e sem deformação. A força de um passo na batida depende do
  passo e não serve para dimensionar: use o pico de 10 ms ou a energia da pancada (ADR 0170).
- Atrito seco com um coeficiente só, sem diferença entre partida e movimento.
- Subconjunto móvel não é aceito.
- A junta de came mantém o seguidor encostado: ela puxa se a mola não der conta. Para ver o seguidor descolar, use
  contato entre as peças no lugar da junta.
