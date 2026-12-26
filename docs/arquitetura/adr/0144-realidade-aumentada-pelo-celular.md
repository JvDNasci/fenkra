# ADR 0144: realidade aumentada pelo próprio celular

- **Situação:** aceita, Experimental
- **Data:** 2026-12-26
- **Itens:** B184 (e o visualizador do cliente, B156)

## Contexto

O cliente quer ver a peça no lugar, em tamanho real. Fazer um aplicativo de celular ou levar uma biblioteca de
realidade aumentada na página traria manutenção, peso e licença. Os sistemas de celular e tablet já têm um visualizador próprio.

## Decisão

1. **O aparelho faz a realidade aumentada.** O Fenkra grava `index.html`, `modelo.glb` e `modelo.usdz`. A página
   reconhece o aparelho por JavaScript e mostra um botão só, "Ver no ambiente": o link `rel="ar"` para o USDZ, onde o
   navegador o reconhece, ou o endereço `intent` para o GLB, no outro sistema. Em computador ou aparelho sem suporte,
   uma frase manda abrir no celular pelo código QR. Nenhuma biblioteca vai junto.
2. **Metro, Y para cima, no chão.** O modelo sai apoiado em zero e centrado, com a escala travada nos dois links.
3. **GLB sem extensões.** O pacote `.fkv` usa normais compactas, que o visualizador do aparelho não lista entre as aceitas.
   Este GLB é outro, com uma parte por cor. O USDZ leva USD de texto, também com uma malha por cor.
4. **Só endereço público.** O aplicativo de realidade aumentada busca o modelo pela internet, então `http://`, arquivo local, número de rede
   e nome interno são recusados, com a explicação. Sem endereço, a pasta sai sem o código QR e o botão não funciona em parte dos aparelhos.
5. **QR próprio.** Modo byte, correção M, versões 1 a 10 (213 letras). É pouco código e não pede dependência nova.
6. **Limites avisados.** Acima de 10 MB, 100 mil triângulos ou 10 cores, o painel avisa. GLB acima de 15 MB não é
   gravado e a mensagem sugere a versão simplificada.
7. **Nada de quem exporta.** Sem nome de projeto, de peça, pasta, usuário ou e-mail. O título é o que a pessoa digita.
8. **Pasta nova a cada exportação**, para não cobrir o `index.html` de um site que já esteja na pasta escolhida.

## Alternativas

- **Biblioteca de visualização 3D na página:** não autorizada e desnecessária para abrir o visualizador do aparelho.
- **WebXR:** daria controle da cena, mas não funciona em parte dos celulares e pede código próprio de 3D.
- **Servir a pasta do próprio computador:** o visualizador exige HTTPS público; abrir a máquina para a internet é risco.

## Consequências

- Continua **Experimental** até abrir em celulares de verdade dos dois sistemas. Em especial, falta confirmar que o
  aparelho aceita USD de texto dentro do USDZ; se não aceitar, será preciso escrever o USD binário.
- Quem publica precisa de um site que entregue `.usdz` com o tipo `model/vnd.usdz+zip`.
- A medida na câmera é aproximada e a página avisa para não conferir encaixe por ela.
