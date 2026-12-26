# ADR 0156: filete em camadas e filete de face

- **Situação:** proposta (escrita sem compilar; os testes rodam na build do lote)
- **Data:** 2026-12-26
- **Mudou em:** ADR 0165 (o primeiro caminho também é conferido; a união local é a primeira camada)
- **Itens:** seção do motor em `docs/produto/plano-indicadores.md`, etapas A, B e C

## Contexto

O filete do kernel falha em peças com arestas minúsculas, faces divididas e raio perto do limite, e não liga
duas faces que não dividem aresta. Trocar o motor inteiro mudaria peças que já abrem certas.

## Decisão

1. **O caminho de hoje vem sempre primeiro.** As camadas só entram quando ele falha, então o que já funcionava
   continua igual. Um filete que falhava pode passar a sair, com aviso.
2. **Etapa A, nesta ordem:** peça preparada (faces iguais unidas, arestas menores que 0,001 mm fora, tolerâncias
   refeitas), arestas em outra ordem, uma aresta por vez, seção exata e raio 0,01% menor. Cada tentativa só vale
   com sólido válido e volume diferente. A preparação é recusada se mudar o volume da peça.
3. **Etapa B, seção exata.** Entre planos, cilindros paralelos e faces de mesmo eixo (plano, cilindro e cone), o
   filete é um arco varrido em reta ou em volta do eixo, somado ou subtraído da peça.
4. **Etapa C, filete de face, experimental.** Sem aresta comum, o programa tira as faces que ficam entre as duas,
   arredonda a aresta que nasce e confere que a peça original não atravessa a esfera. Se a retirada falha, usa a
   seção exata, que deixa vazio o que estiver por baixo do arco; o aviso diz isso.
5. **A pessoa sempre fica sabendo.** Todo resultado de camada nova termina com aviso, que diz o que mudou.
6. **O lado da esfera é um campo opcional** (`EdgeExtra.lado`). Arquivo antigo abre no automático e, no
   automático, o campo não é gravado.
7. **O banco de filetes mede, não promete.** Ele imprime a taxa com e sem as camadas e só exige que elas não
   percam caso resolvido nem entreguem volume errado.

## Consequências e limites

- Raio constante. Superfície livre só funciona quando a retirada das faces do meio dá certo.
- Faces paralelas não têm solução com raio livre: o caminho é o arredondamento completo.
- Na seção exata, o filete só termina em pontas planas.
- Escolhe-se uma face de cada lado; faces tangentes seguem apenas pela propagação do filete do kernel.
- Um filete que falha demora mais, porque tenta todos os caminhos antes de responder.
