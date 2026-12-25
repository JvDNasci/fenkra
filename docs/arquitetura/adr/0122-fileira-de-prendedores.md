# ADR 0122 — Fileira de prendedores: uma regra na face, componentes por transformação e furos de série

- **Situação:** aceito
- **Data:** 2026-12-25
- **Itens:** B621 (com B42, B43, B63, B98, B375)

## Contexto

Painel rebitado tem centenas de prendedores que seguem uma borda, quase sempre numa face curva. O que
existia resolve outros casos: preencher furos parte de furos prontos, a pilha e o conjunto pedem um alvo
por prendedor, a repetição de componente copia por vetor ou ângulo e a série de furos tem um eixo por
recurso. Faltava a regra que gera as posições.

Restrição por prendedor também não serve: 500 concêntricas entram no solucionador sem acrescentar nada.

## Decisão

1. **A fileira guarda a regra, não as posições.** Peça, face de apoio, guia (arestas em cadeia ou curva da
   peça), distância, passo ou quantidade, folgas, linhas, alternância e tipo. O calculado é refeito quando
   muda a assinatura: regra, forma das peças atravessadas e posição relativa entre elas.
2. **Medida sobre a face.** O lugar na guia sai do comprimento de arco. Da guia para dentro, o ponto anda
   na superfície e a direção gira com a normal. No cilindro, 12 mm são 12 mm de arco.
3. **Eixo = normal da face no ponto.** Nunca copiado do vizinho.
4. **Chave (linha, posição).** Trocar tipo, diâmetro ou folga mantém chaves, componentes e exceções. Pular
   ou trocar um só é uma exceção guardada nessa chave.
5. **Componentes comuns, presos por transformação.** Cada prendedor é um nó da montagem com posição
   relativa à peça da face, sem restrição. Os iguais apontam para o mesmo arquivo da biblioteca, logo uma
   malha só na tela. A partir de 200 componentes a malha usada é a mais leve, com opção de mudar.
6. **Furos pela série que já existe**, com o eixo `Fileira`. Cada peça recebe um comando de furo por
   diâmetro, boca e profundidade, com todos os centros. O furo ganhou uma direção por centro
   (`HoleExtra::dirs`), porque na face curva cada um tem a sua.
7. **Medida na forma sem os furos da montagem.** Com eles, o eixo cairia no próprio furo e a pega sumiria.
8. **Painel aberto não grava nas peças.** Os prendedores aparecem na hora; os furos, ao concluir.
9. **Mínimos de borda e passo só avisam.** São regra prática editável, de fonte secundária, e assim
   aparecem na tela. A fileira nunca muda por causa deles.
10. **Esconder peça não muda a fileira.** Peça já atravessada conta mesmo escondida.
11. **Escareado feito por uma revolução só.** A ferramenta era a união de cilindro, cone e tampa. A boca do
    cone fica no ponto da face, e em face curva esse círculo encosta nela em dois pontos. Aí a booleana às
    vezes não cortava, ou deixava um sólido inválido, sem erro: em 500 furos, 66 faces a menos. Com o
    perfil girado de uma vez a forma é a mesma e o corte sai certo. Nas fileiras a costura fica a 45° dos
    pontos de contato; nos outros furos ela não muda, porque arquivos antigos acham arestas pelo ponto médio.
12. **Um assistente só.** Família, tamanho, comprimento, arruela, porca e a troca de um ponto se editam no
    Assistente de prendedores (B98): a fileira é uma linha da tabela e, aberta, lista os pontos. A caixa da
    fileira ficou com posições, furos e pular. O ponto da fileira não é gravado como `Pilha`: a pilha se
    prende por restrições, o que a decisão 5 evita: 27 parafusos com duas arruelas e porca já seriam 108
    componentes no solucionador. O assistente manda na regra; a fileira refaz as peças.
13. **Furo de fileira tem dono.** Preencher furos pula os eixos das fileiras.

## Consequências

- O comprimento preso e a pilha valem para a fileira inteira; por ponto mudam só família e tamanho.
- Troca de rebite por pino com colar é uma mudança de dado: furo, comprimento e lista seguem.
- A peça furada depende da fileira pelo link da série; isolar o furo numa peça tira só ela.
- A guia precisa ser da mesma peça da face de apoio.
- Peças dentro de subconjunto não são atravessadas. O rebite aparece sem a segunda cabeça formada.
- Medido com 500 rebites num painel de 2,6 m, com o computador ocupado: cálculo 0,6 s, atualização sem
  mudança 1 ms, solução 0,2 ms, composição da vista 86 ms, um só arquivo de rebite e uma só malha.
- Os furos são a parte cara. Recalcular uma peça com 500 furos escareados levou cerca de 45 s: 7 s para
  montar as ferramentas, 6 s de interseção e 22 s para o kernel classificar cada furo contra uma face com
  todas as bordas. Essa última parte cresce com o quadrado dos furos. O painel avisa acima de 200, e dá
  para concluir sem furar. O recálculo ainda trava a tela, como na série de furos.
- Arquivo antigo abre igual: os campos novos só são escritos quando há fileira.

## Alternativas descartadas

- **Edição do prendedor na caixa da fileira:** existiu na primeira versão e repetia o assistente.
- **Gravar cada ponto como pilha manual:** mesma tabela, mas com restrições por peça e o eixo solto da face.
- **Repetição de componente com vetor por passo:** não conhece a face; em curva, o eixo sairia errado.
- **Um recurso de furo por prendedor:** 500 comandos na árvore da peça e 500 recálculos.
- **Restrições concêntricas:** custo no solucionador e nenhum grau de liberdade a mais para tirar.
