# ADR 0115: traçador de caminhos próprio em processador para a imagem final

Data: 25/12/2026. Item: B157 e B586.

## Contexto
A vista em tempo real (wgpu) serve para trabalhar, mas não dá sombra de área, vidro, luz indireta nem
imagem maior que a janela. O texto antigo do B157 dizia que não haveria traçado próprio. A pessoa pediu
um modo de render com controle de luz, qualidade e filmagem.

## Decisão
Crate `fenkra-render`, sem interface e sem o kernel: traçado de caminhos progressivo em processador,
em vários fios, com semente fixa. Recebe malhas, materiais, luzes e câmera. O app só converte o
documento e mostra o resultado. GIF próprio; MP4 só pelo `ffmpeg` que a pessoa tiver instalado,
chamado como processo externo com lista de argumentos.

## Motivos
- Roda em qualquer computador que já roda o programa, sem exigir placa com traçado por hardware.
- Mesma cena, mesma imagem: testável contra contas feitas à mão.
- Nenhuma dependência nova: só `glam` e `image`, já usados.
- Ligar um motor de terceiros traria tamanho, licença e uma conversão de materiais para manter.

## Consequências
- Mais lento que um motor com placa de vídeo. A árvore de caixas em `f32` e os ladrilhos deixam uma
  troca futura do núcleo (por computação na placa) sem mexer na interface.
- O modelo de material é simples (metal, rugosidade, vidro, verniz, emissão): sem subsuperfície,
  anisotropia nem dispersão.
