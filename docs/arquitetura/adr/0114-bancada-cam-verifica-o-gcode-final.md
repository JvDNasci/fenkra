# ADR 0114: bancada CAM 2.5D que verifica o G-code final

Data: 2026-12-25. Estado: proposta (B308, primeira parte; começo do B171).

## Contexto

O Fenkra modela, desenha e exporta contornos, mas não gera programa de máquina. O primeiro escopo é fresa de
três eixos com a ferramenta parada em Z durante o corte (2.5D) e corte 2D por laser ou plasma, numa peça só.
Um programa errado quebra ferramenta e machuca gente, então a verificação faz parte da decisão.

## Decisão

1. **Crate `fenkra-cam` sem interface e sem OpenCASCADE.** Recebe caixa, faces, cilindros e arestas já em
   pontos (`AlvoGeo`) e a malha da peça. Quem fala com o sólido é `fenkra-solidos/src/cam_geo.rs`, pelas chaves
   estáveis do ADR 0010.
2. **O que a pessoa define fica no documento** (`Document::cam`, com `serde default`): bloco, zero, máquina,
   pós-processador e operações, cada uma com **cópia** da ferramenta. Mexer na biblioteca não muda programa
   antigo. O caminho calculado não é gravado; a operação guarda só a assinatura do que foi calculado.
3. **O que se verifica é o texto do G-code**, não o caminho interno: o programa é escrito, lido de volta por um
   interpretador próprio e simulado. Erro do pós-processador ou do cabeçalho editado aparece como erro. Código
   que o interpretador não conhece bloqueia a exportação.
4. **Duas conferências independentes.** Mapa de alturas ao longo do tempo: rápido no material, cabo e
   porta-ferramenta contra o que ainda não foi cortado. Áreas exatas por nível (deslocamento e booleana de
   polígonos): corte que entra na peça. A segunda não depende do tamanho da célula.
5. **Uma porta de saída.** `exportar` só devolve texto com as assinaturas em dia e sem problema grave. O aviso
   de simular sem material entra no arquivo mesmo que a pessoa o tire do modelo.
6. **Deslocamento de contorno** com `clipper2-rust` (BSL-1.0, já no projeto). O deslocamento do kernel pediria
   OpenCASCADE no crate; o encaixe de peças que já existe só posiciona polígonos.

## Como cresce

`simula`, `verifica`, `interprete` e `pos` trabalham com movimentos XYZ e servem para três eixos em superfície: entra
um tipo novo em `TipoOp` e um gerador em `operacoes`, e a ponta esférica entra em `Ponta`. Torneamento troca o mapa
de alturas por um perfil raio × comprimento e precisa de G18 no interpretador; o resto se mantém.

## Consequências e limites

- Mapa de alturas não representa rebaixo por baixo; em 2.5D ele não existe.
- Bolsão aberto na lateral é tratado como fechado. Não há pontes de fixação nem entrada tangencial da fresa.
- Garras e corpo da máquina não são conhecidos: por isso o aviso na tela e no arquivo.
- O tempo não conta aceleração nem troca de ferramenta.
