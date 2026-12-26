# ADR 0139: tubulação e chicote sobre o que a peça já tem

- **Situação:** aceita
- **Data:** 2026-12-26
- **Itens:** B127, B128, B138, B176, B574

## Contexto

Faltavam rota de tubo por pontos, conexões, isométrico, chicote e molde de oficina. O tubo dobrado de um
sólido só, a tabela de dobras e o encaixe entre tubos já existiam na bancada Estrutural.

## Decisão

1. **A rota não é um comando novo.** Ela grava uma polilinha de pontos e um membro de tubo redondo com cantos
   em dobra de dobradeira. O painel lê a rota do membro toda vez, então a árvore, a lista de corte e a tabela
   de dobras não têm uma segunda versão dos dados.
2. **A tabela se confere sozinha.** Os pontos são refeitos só com avanço, giro, ângulo e raio, e a maior
   diferença aparece no painel.
3. **Limites são da pessoa.** Raio mínimo e reto mínimo só avisam quando digitados.
4. **Conexão é peça paramétrica.** Cada família vira um documento com parâmetros. Nenhuma medida é atribuída a
   norma; norma digitada sem fonte sai como sugestão.
5. **Conexões da rota e chicotes ficam nas propriedades da peça**, em JSON, como já ficam as medidas reais do
   tubo. O formato do arquivo não muda e versões antigas abrem a peça.
6. **Um furo, três usos.** O rasgo de passagem é calculado num lugar (`furos_de_passagem`) e serve ao sólido, ao
   molde de papel e ao NC1.
7. **Um painel com abas.** Rota, conexões, isométrico, chicote e molde ficam num só comando da barra.

## Alternativas

- Tipo de comando próprio para a rota: exigiria repetir dobra, lista de corte e desenho do tubo.
- Feixe do chicote como sólido: o diâmetro é estimado, e um sólido passaria por medida certa.
- Medidas de catálogo embutidas: não há fonte conferida para elas.

## Consequências

- Rota com guia que não seja uma polilinha de pontos digitados (sketch, aresta) continua no comando Membro; o
  painel não a lista.
- A conexão posta na rota entra na lista e no isométrico, mas não no 3D, e o comprimento do tubo não desconta o
  encaixe dela. A folha diz isso.
- O chicote não confere colisão com a peça e não lê formatos de troca de cablagem.
- O sentido horário do contorno interno (IK) do NC1 não foi confirmado na especificação: o arquivo o marca como
  experimental.
