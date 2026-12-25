# Sketch
comando: sketch
conferida: campos=2f97cb motor=9ab31f textos=e78a4b
decisoes: 0092

## Para que serve
Desenhar em 2D, num plano ou numa face, o contorno que os outros comandos transformam em peça.

## Como pensar
É uma folha presa ao espaço. O desenho não vira sólido sozinho: extrusão, revolução, furo e varredura leem o sketch e refazem a peça quando ele muda. As curvas são livres até que restrições e cotas as prendam.

## Passos
1. Escolha o plano ou a face (sem escolha, vale o plano XY). 2. Desenhe, restrinja e cote. 3. Concluir volta para a peça.

## Quando dá errado
Plano ou face que sumiu deixa o sketch com referência perdida: escolha outro apoio. Perfil aberto não vira sólido: feche o contorno, ou use a extrusão com parede fina.
