# ADR 0127: superfície em 3 eixos pela queda da esfera sobre a malha

Data: 2026-12-25. Estado: proposta (B588, primeira fatia).

## Contexto

A bancada só cortava com a ferramenta parada em Z. Falta acabar superfície curva com fresa de ponta esférica, com
altura de crista controlada e a garantia de não entrar na peça.

## Decisão

1. **Queda da esfera.** Em cada ponto visto de cima, a esfera desce até encostar em face, aresta ou vértice da
   malha fina da peça **inteira**, não só da face escolhida. Assim a parede vizinha também protege o caminho.
2. **Passes paralelos a X ou Y**, ligados por cima da própria superfície. A distância sai da crista pedida,
   p = 2√(2rh − h²), e encolhe por √(1 − n²) na ladeira de lado (n é a parte da normal na direção do passo).
3. **Na beira de uma ladeira o centro da esfera sai da silhueta** até a face acabar; em topo plano não sai.
4. **Camadas opcionais** antes do acabamento: o mesmo caminho erguido de um passe por vez. Não é o desbaste em
   níveis do B588, que continua aberto; evita que a ponta esférica encontre o bloco inteiro de uma vez.
5. **Conferência no G-code lido de volta** (ADR 0114): em cada ponto, a esfera diminuída da folga não pode estar
   abaixo de onde pararia. O mapa de alturas ganhou o perfil esférico e compara o resultado por outro caminho.

## Consequências e limites

- A precisão é a da malha fina (0,01 mm) mais a tolerância do preparo.
- A crista é a do plano tangente. Em curva convexa com raio parecido com o da ponta ela fica maior.
- Parede com mais de 75° ao lado dos passes não tem crista garantida: sai aviso.
- Ficam para as próximas fatias: desbaste em níveis de Z, fresa toroidal, passes em outra direção, nível
  constante e resto de cantos.
