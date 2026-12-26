# ADR 0165: conferência do filete e união local das faces divididas

- **Situação:** proposta (escrita sem compilar; os testes rodam na build do lote)
- **Data:** 2026-12-26
- **Itens:** B494. Muda os pontos 1 e 2 do ADR 0156

## Contexto

No banco de cem filetes, três saíam com o volume errado em 0,78%, 3,89% e 9,34% do que o filete muda, sem aviso.
Os três são o mesmo caso: uma caixa em que cada lado chega dividido em duas faces no mesmo plano. A emenda chega
ao vértice da ponta da aresta, o kernel conta uma aresta a mais no canto e fecha a ponta com um remendo de forma
livre, no lugar de prolongar o filete até a face da ponta. O remendo passa da peça (21,96 numa altura de 20, com
raio 12) e a verificação de validade aprova. O ADR 0156 só tentava outro caminho quando o primeiro falhava.

## Decisão

1. **Todo filete é conferido** (`filete_conferir`), inclusive o do primeiro caminho. Só se olham as faces que
   mudaram:
   - casco fechado e faces novas válidas;
   - volume que mudou, comparado com a conta local. Com 2β entre as normais, a seção tem r²(tan β − β);
   - cada face nova está numa superfície que já existia, do mesmo lado, ou tem o raio pedido, ou é um remendo num
     canto onde a forma não é única (mais de um filete, quatro arestas ou aresta suave);
   - cada face do filete encosta sem quina nas vizinhas.
2. **Margem do volume.** Aresta reta entre planos que termina em plano: 0,1%, porque a conta é exata, com a
   inclinação da ponta. Nos outros casos é uma faixa: com x = curvatura · max(r, T), a área muda no máximo pelo
   fator (1 ± x)⁻³, as pontas somam ou tiram até o alcance do contato, e há 10% para a soma por pontos. Com outra
   face no caminho (furo, ressalto) vale só o teto.
3. **Raio na forma livre.** Uma das curvaturas principais tem de ser 1/r, com 2% de folga em sete de cada dez
   pontos. Medido: filetes de cilindros cruzados ficam a até 1,2%; o remendo errado tem mediana de 11%.
4. **Reprovado, tenta a próxima camada.** Se nenhuma passa, casco aberto ou peça igual é erro; o resto sai com um
   aviso que diz o defeito. Chapa, edição direta e filete de superfície não têm onde mostrar aviso: ali é erro.
5. **A primeira camada passa a ser a união local** (`filete_unir_emendas`): só as faces divididas que tocam o
   caminho do filete, com o nome das faces levado pelo histórico. O resto da peça não muda.
6. **Pino encostado numa borda reta.** A seção exata dá a volta inteira e é aparada pelo plano da borda. Borda
   curva, rasgo ou rebaixo no caminho dão erro com o motivo, a aresta e o maior raio que sai.

## Consequências e limites

- O chanfro não é conferido.
- Em "todas as arestas" o kernel deixa de fora as que não aceitam o raio, e a conferência não sabe quais: ali não
  há conta de volume nem de raio.
- No raio variável e no assimétrico não se confere o raio, só a faixa de volume.
- Filete parcial ou mínimo: a peça recortada é conferida sem a conta de volume.
- Com furo ou ressalto no caminho, um filete a mais em outra aresta pode caber no teto de volume.
- Numa superfície aberta não há volume; valem as faces e a tangência.
- O custo da conferência ainda não foi medido. O banco imprime o tempo com e sem as camadas.

## Alternativas descartadas

- Unir as faces de toda peça antes de todo filete: muda nomes e arestas longe do filete e custa em toda peça.
- Aumentar a tolerância ou aceitar o remendo com aviso: o volume continuaria errado.
