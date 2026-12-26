# ADR 0157: entrada de comando por qualquer geometria

- **Situação:** proposta (escrita sem compilar; os testes rodam na próxima build)
- **Data:** 2026-12-26

## Contexto

Extrusão, revolução, furo, reforço, varredura e os comandos de chapa guardavam só `sketch: Id`. Para dobrar na
linha em que um plano corta a aba era preciso abrir um esboço e desenhar a linha à mão. As curvas e superfícies de
referência já sabiam calcular interseção, projeção, borda e cópia de aresta.

## Decisão

1. **O campo continua `sketch: Id` e pode apontar para qualquer elemento de `references`.** Não há tipo novo nem
   terceiro sistema: a origem é um `RefKind`. O arquivo antigo abre igual e nenhum comando muda de formato.
2. **`Ctx::sketch` é a porta única.** Se o Id não é de esboço, `entrada_perfil.rs` calcula a referência no ponto da
   linha do tempo do comando e devolve o mesmo `EvalSketch`. Todos os comandos ganham as origens de uma vez.
3. **O plano sai da origem.** Curva plana usa o próprio plano. Reta usa a face em que está, depois o plano da
   interseção ou da projeção, depois o esboço; sem nada disso, o plano mais deitado que a contém. Contorno de face
   usa a normal para fora, então extrudar cresce e recortar entra.
4. **Uma caixa só** (`entrada_ui.rs`), sobre `campo_unico`, para todos os campos desse tipo, com "Criar aqui". O
   painel só lê o documento: ele grava um id reservado, e o editor o troca pelo elemento criado no mesmo quadro.
5. **Trocar de aresta reaproveita a curva** que a caixa criou, se só aquele comando a usa.
6. **Clique em face não vira contorno sozinho.** Muitos comandos usam o clique na face para outra coisa; o contorno
   é pedido em "Criar aqui".

## Consequências

- Curva fechada de referência que já servia de perfil mantém o plano e o sentido de antes.
- A dobra por linha não declarava a linha entre as entradas (`FeatureKind::walk`): editar o esboço não refazia a
  dobra. Corrigido junto, porque a caixa depende disso.
- Ficou de fora: setas de arrastar sem esboço, desvio em Z e veneziana na caixa comum, vários contornos de uma só
  interseção.
