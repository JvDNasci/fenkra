# Kart, segunda rodada (B416)

A primeira rodada foi reprovada por parecer tosca e não funcionar: 84 de 84 peças fixas, uma restrição,
rodas de corrente em disco liso, corrente invertida, eixo que não girava e peças soltas no ar. Aqui o
kart nasce pelo que se move. Só entra peça nova quando o conjunto anterior passa nas provas.

## Situação

| Parte | Estado |
|---|---|
| Etapa 1, chassi rolante: contas, peças, restrições, juntas e provas | escrita, contas rodadas; **nada executado no kernel** |
| Etapas 2 a 4 | só plano |

Arquivos: `kart2.py` (medidas, contas e roteiro), `kart2.rs` (transmissão, esféricas e provas),
`roteiro.sh` (tudo em ordem). Dependem da prova do avião, `validacao/aviao` (`aviao.py` e `oficina.rs`),
que ainda está em outro ramo: integrar aquele antes. Ele também traz a correção da junta longe da origem
da peça, de que as mangas e a coluna precisam.

```bash
cargo build --release -p fenkra-app --example oficina_aviao
cargo build --release -p fenkra-montagem --example kart2
bash validacao/kart2/roteiro.sh OFICINA_AVIAO.exe KART2.exe PASTA_FORA_DO_GIT
```

## Etapa 1: chassi rolante

Tudo num `.fka` só, porque junta e acoplamento não atravessam subconjunto. Só o quadro é fixo.

| Conjunto | O que prende | O que sobra |
|---|---|---|
| Eixo traseiro com cubos, rodas, disco e coroa | mancais no furo do suporte, com flange; cada peça por eixo, encosto e chaveta | girar |
| Motor, árvore e pinhão | motor na mesa por dois furos; pinhão no ombro da árvore | girar, ligado ao eixo por 11:82 no mesmo sentido |
| Corrente | origem no eixo do pinhão, segundo centro no eixo da coroa, plano medido do meio do kart | nada (corpo parado) |
| Mangas e rodas dianteiras | revolução no pino-mestre e na ponta de eixo | esterçar e girar |
| Coluna, volante e tirantes | coluna no suporte, ±45°; tirantes com esférica nas duas pontas | girar o volante; cada tirante em si mesmo |

São 26 componentes, 45 restrições, 7 revoluções, 4 esféricas e 1 acoplamento. Devem sobrar **6 graus**:
eixo com motor, direção, duas rodas dianteiras e o giro próprio dos dois tirantes.

### Contas, rodadas em Python

- Corrente 219, 11 e 82 dentes, 106 elos: fecha em **213,177 mm** entre centros. O motor sai dessa conta.
- Coroa a 34,3 mm do chão.
- Dente e rolo: o pinhão gira −15,304° e a coroa 0,144° para o vão cair no rolo do meio. Sobram até
  0,19 mm no pinhão e 0,21 mm na coroa, porque o gerador espaça os rolos pelo arco, e não pela corda.
- Direção: braço apontado para o meio do eixo traseiro, tirante de 296,726 mm.

| Volante | Manga esquerda | Manga direita |
|---|---|---|
| −45° | −16,092° | −28,783° |
| −20° | −9,071° | −11,418° |
| 20° | 11,418° | 9,071° |
| 45° | 28,783° | 16,092° |

A roda de dentro vira mais, como deve, mas passa do ideal: a 45° ela faz 28,8° e a geometria de Ackermann
pediria 19,7° para a de fora em 16,1°. Movimenta e serve à prova; para um kart de verdade, falta ajustar
o braço e a placa da coluna.

### Simplificações desta etapa

- Pino-mestre a prumo. A primeira rodada previa 12° de cáster: entra depois que a direção passar nas provas.
- Distância entre pinos-mestres de 700 mm, e não 640, para o pneu virar sem tocar o quadro.
- Longarinas retas. As dobradas voltam na etapa 2.
- Mancais, terminais e rolamentos são sólidos simples, com folga de 0,1 a 0,3 mm no raio.

## Provas

`kart2 fechar` reprova se qualquer uma falhar:

1. a montagem resolve e só o quadro está fixo;
2. sobram exatamente 6 graus;
3. volante em ±20° e ±45°: as duas mangas no ângulo da tabela, a 0,01°;
4. 82° no motor viram 11° no eixo traseiro;
5. cada roda dianteira gira 90° sem mexer no eixo nem na direção;
6. nenhuma interferência acima de 1 mm³ no neutro e em cada prova.

O volume comum da corrente com a coroa e o pinhão sai em linha própria e **não reprova**: pelo desvio
acima ele não deve ser zero no neutro, e com o eixo girado a corrente parada não acompanha os dentes. O
número tem de ser lido e registrado.

"Nada flutuando" não tem prova automática. O que protege: cada peça só entra com restrição ou junta até
o quadro, e isso aparece na contagem de graus. Contato físico se confere nas fotos.

## Etapas seguintes

| Etapa | Entra | Pronta quando |
|---|---|---|
| 2. Quadro e apoios | longarinas dobradas, cáster, para-choques, barras laterais, assoalho, banco com escoras até o quadro | todo tubo termina em outro tubo; provas da etapa 1 continuam passando |
| 3. Comandos | pedais com junta e batente, cabo do acelerador, freio com linha ligada nas duas pontas, protetor de corrente, escapamento, tanque | pedais giram nos limites sem tocar a direção |
| 4. Acabamento e folhas | carenagens ocas, fixadores, lista de peças, vistas com cotas | toda peça do conjunto está na lista; folhas sem cota faltando |

Ficaram fora do conjunto na primeira rodada e têm de entrar: pino-mestre, chaveta, rolamento dianteiro,
terminal, mancal da coluna e fixadores. Na etapa 1 já há pino, mancais e suporte da coluna; a chaveta é só
restrição. Na etapa 2, trocar o mancal simples pelo rolamento 6010 (50 × 80 × 16) e o terminal pelo rotular,
que a biblioteca já tem.

### Parte pela interface

O item pede medir a intuitividade. Depois das provas, refazer com mouse, num arquivo novo, e anotar
tempo, erros e cliques: roda dianteira e manga (Restrição rápida), manga direita (Espelhar componente),
disco entre pastilhas (Largura), parafusos dos cubos (Reusar padrão), conferência (Graus livres) e folha
da direção (explosão da vista). Roteiro como esse só vale executado; aqui não foi.

Fotos: conjunto em perspectiva, de cima e de lado; transmissão de perto; direção em −45°, 0 e 45°; eixo
traseiro de trás; explosão da direção.

## O que o Fenkra ainda não permite

Lido no código deste ramo, sem abrir o programa.

| Limite | Efeito no kart | Saída usada aqui |
|---|---|---|
| Gerar transmissão cria eixos próprios e fixos; não aceita os da montagem | coroa e pinhão não ficariam no eixo e na árvore | peças geradas à parte e montadas por restrição |
| Corrente é corpo parado; só os rolos do registro da transmissão andam na tela | a corrente não corre com o eixo | corrente parada |
| O gerador não casa o giro das rodas com os rolos e os espaça pelo arco | dente encosta no rolo | giro calculado em `kart2.py`; sobra o desvio de 0,2 mm |
| A corrente só se refaz pelo comando de transmissão, com as peças que ele criou | mudar dentes ou centros aqui não refaz a corrente nem os elos | rodar o roteiro inteiro |
| Junta e acoplamento não ligam peças de subconjuntos diferentes | transmissão e direção não podem ser subconjuntos separados | um `.fka` só |
| MCP e linha de comando não criam juntas | um agente não monta mecanismo sem programa próprio | `oficina.rs` e `kart2.rs` |
| Não há prova automática de peça sem contato | "flutuando" depende de olhar | contagem de graus e fotos |
| Cabo é só relação entre cursos | o cabo do acelerador não se deforma | etapa 3: desenhar parado |

A oficina do avião só cria revolução e só gera peças modeladas; `kart2.rs` cobre a diferença.

## Riscos ao executar

- `kart2.rs` nunca foi compilado, e nenhuma peça passou pelo kernel. Comece por `pecas`.
- A oficina procura cada face por um ponto a até 0,5 mm. Ponto errado para com o nome da peça e a distância.
- As folgas entre peças foram pensadas no papel; interferência no neutro é provável na primeira execução.
