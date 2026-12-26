# ADR 0137: cena em GLB e render externo pelo Blender

- **Situação:** aceita
- **Data:** 2026-12-25
- **Itens:** B140, B183 (e a linha do tempo do B586, que alimenta os dois traçadores)

## Contexto

O traçador próprio (ADR 0115) roda no processador e não depende de nada. Quem tem placa de vídeo e quer
imagem grande ou filme longo precisa de outro motor. O Cycles faz isso, mas embuti-lo traria uma dependência
pesada e outra licença para dentro do programa.

## Decisão

1. **Programa à parte.** O Fenkra grava uma pasta e abre o Blender que a pessoa já tem, sem janela. Nada do
   Blender é distribuído nem ligado ao Fenkra. Sem ele, o painel avisa e grava os mesmos arquivos.
2. **Três arquivos.** `cena.glb` leva corpos, materiais, luzes e câmera para qualquer programa que leia glTF.
   `ambiente.hdr` leva a luz do estúdio. `render_cena.py` monta tudo no Blender e tem os dados dentro.
3. **O script refaz luzes e câmera.** O glTF não tem painel de luz, sol com tamanho, lente nem ambiente. No GLB
   o painel sai como foco aberto, aproximado, e as intensidades seguem a escala do Fenkra. O script apaga essas
   luzes e cria as exatas.
4. **Potência das luzes.** Sol recebe a irradiância; ponto e foco, 4π × intensidade; painel, π × radiância ×
   área. Medido no Blender 4.4 com placa branca e irradiância 2,5: 0,799 contra 0,796 esperado nas quatro.
5. **Um processo, um dono.** O cancelamento usa só o processo que o Fenkra criou. A entrada padrão dele fica
   aberta e o script a vigia: se o Fenkra fechar ou cair, o Blender encerra sozinho.
6. **Andamento por texto.** O script imprime linhas `FENKRA ...` e o Cycles, `Sample a/b`. Cada quadro é gravado
   com nome provisório e só ganha o final quando está inteiro, então um filme parado continua de onde estava.

## Alternativas

- Biblioteca do Cycles dentro do programa: mais integrada, porém com compilação e licenças de terceiros.
- Só o GLB, com a pessoa montando a cena: perde o ambiente, o painel de luz, a lente e o filme.

## Consequências

- As duas imagens são parecidas, não iguais: o tom "Filme" usa a curva do Blender (AgX).
- Textura vai projetada pelas três direções do mundo, com emenda seca onde o traçador próprio mistura.
- O script foi exercitado à mão no Blender 4.4. Outras versões não foram conferidas.
