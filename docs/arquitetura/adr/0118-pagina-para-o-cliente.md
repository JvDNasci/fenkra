# ADR 0118: página para o cliente no mesmo visualizador, com casca externa (B604)

Data: 2026-12-25. Estado: aceita. Item: B604.

## Contexto

O visualizador do ADR 0065 é uma ferramenta de engenharia. O cliente que recebe o projeto é leigo, muitas
vezes no celular, e quem envia não quer entregar árvore, parâmetros, nomes internos nem caminhos.

## Decisão

1. **Um visualizador só.** O modo cliente é uma camada (`web/cliente.js` e `cliente.css`) injetada na
   mesma página quando há capa. O 3D, a leitura do pacote, o corte, a medida e as folhas são os mesmos.
2. **A capa é configuração** (`cliente` em `.visualizacao.json` ou nas preferências do aplicativo).
   Nenhum nome é tirado do computador ou do documento sem a pessoa escrever.
3. **Simplificado é casca por visibilidade.** Fica o triângulo de que sai algum raio (normal e 26
   direções, em quatro pontos) sem bater em nada. É feito sobre o pacote pronto, sem kernel. Uma peça
   fechada dentro de outra desaparece; uma que se vê por uma fresta menor que o passo das direções pode
   perder pedaços. Os corpos viram um por cor, o que também desfaz a lista de peças.
4. **Rede proibida pela própria página** (`Content-Security-Policy` com `connect-src 'none'`), e o modo
   cliente ignora `?src=`, mensagens e arquivo arrastado.

## Consequências

- A versão simplificada não tem explosão, passos, corte nem lista: mostrar qualquer um devolveria a
  estrutura que ela protege.
- A casca protege o miolo e o histórico, não a forma de fora, que continua medível na malha.
- A página soma cerca de 800 KB (three.js, fonte de título e o modo cliente) ao pacote em base64.
