# ADR 0154: imagem de referência guardada no documento, fora do sketch

- **Situação:** aceita
- **Data:** 2026-12-26
- **Itens:** B573

## Contexto

Traçar por cima de um desenho escaneado ou de uma foto pede a imagem atrás das curvas, na escala certa. Ela é
grande, vem de fora e não faz parte da geometria.

## Decisão

1. **Uma imagem por sketch, em `Document::imagens_sketch`.** Fora do `SketchData`, como as cores do sketch: mudar
   a transparência não recalcula a peça nem passa pelo solver.
2. **O arquivo vai dentro do projeto,** em base64, atrás de um `Arc`: o desfazer copia o documento sem copiar a
   imagem. Um projeto mandado para outra pessoa abre com ela.
3. **A mesma porta confere tudo.** O arquivo do disco e o que já está num projeto passam pela mesma função: tipo
   pelo conteúdo (PNG ou JPEG), até 40 MB, até 16000 pixels de lado e 60 megapixels, conferidos antes de
   decodificar. Um projeto recebido merece a mesma desconfiança de um arquivo baixado.
4. **O que se guarda é regravado,** com até 2048 pixels de lado. Sai menor, cabe em qualquer placa de vídeo e
   perde os dados que a câmera põe na foto, como o lugar.
5. **A escala vem de uma medida conhecida.** Dois cliques e a distância real; o primeiro ponto fica parado. A
   altura sai da proporção em pixels, então nenhuma edição deforma o desenho. Depois de calibrar a imagem trava.

## Alternativas

- Guardar só o caminho do arquivo: a imagem some quando o projeto muda de computador.
- Guardar no `SketchData`: cada ajuste recalcularia a peça.
- Várias imagens por sketch: fica para quando houver pedido; dois sketches já resolvem frente e lado.

## Consequências

- Versão antiga do programa abre o arquivo e, ao salvar, perde a imagem.
- O teto do desfazer conta a imagem em cada passo, embora a memória guarde uma só.
- A imagem aparece só com o sketch em edição. Copiar o sketch não copia a imagem.
- A foto com perspectiva não é corrigida: a medida só vale para o plano fotografado de frente.
