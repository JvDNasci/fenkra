# Mapa funcional

A documentação do programa em fichas ligadas. Cada comando tem uma ficha curta: para que serve, como
pensar, o que pede, que função calcula, o que produz, que erros dá, que testes o cobrem e quem são os
irmãos dele. Serve a quem vai programar (pessoa ou IA) e a quem só quer entender o programa.

O padrão vale para qualquer software nosso. O motor em `scripts/mapa/` não sabe nada do Fenkra.

## Usar

```bash
python -I scripts/mapa/mapa.py ver "Filete"        # ficha e vizinhas, menos de 60 linhas
python -I scripts/mapa/mapa.py buscar arredondar   # por palavra ou sinônimo
python -I scripts/mapa/mapa.py irmaos casca        # os parecidos, em qualquer bancada, com o motivo
python -I scripts/mapa/mapa.py quem-usa shell_t    # quem depende de uma função
python -I scripts/mapa/mapa.py gerar               # refaz mapa.json e a página docs/mapa/mapa.html
python -I scripts/mapa/mapa.py conferir            # falha se algo está velho, errado ou sem ficha
```

Consultar antes de abrir código. `ver` e `buscar` refazem o mapa sozinhos quando o código mudou. A página
abre com dois cliques, sem rede.

## Regras

1. **O código manda.** Entrada, campo, função, erro e teste saem do código. À mão só se escreve o que o
   código não diz: para que serve, como pensar, passos e o que fazer quando dá errado.
2. **Todo dado diz de onde veio**: código (arquivo e linha), escrito à mão, ou "não encontrado". O que a
   leitura não achou aparece assim; nunca se completa por palpite.
3. **Um lugar para cada coisa.** Decisão fica no ADR, regra de comando no contrato, detalhe no código. O
   mapa liga, não copia.
4. **Gerado não vai para o git.** `mapa.json` e `mapa.html` mudam a cada linha e dariam conflito entre
   frentes. Vão para o git as fichas, `irmaos.txt`, `pendentes.txt` e `projeto.json`.
5. **Pendência só encolhe.** Comando novo sem ficha faz `conferir` falhar. Escreva a ficha ou aceite a
   pendência com `gerar --aceitar-pendentes`.

## Quando um comando nasce ou muda

1. `gerar`: ele aparece sozinho, com a parte do código.
2. `nova <comando>` abre o rascunho em `docs/mapa/fichas/`. Escreva as quatro partes, em linguagem simples.
3. Irmão que o código não liga entra em `docs/mapa/irmaos.txt`.
4. `carimbar <comando>` diz que a ficha foi relida. Se campos, motor ou textos mudarem depois, `conferir`
   avisa que ela ficou velha. Carimbe só depois de reler.
5. `conferir` sem erros.

Dois ramos que mudaram o mesmo comando: junte, rode `gerar` e `conferir`, releia o que ele apontar.

## Formato

`mapa.json` segue `scripts/mapa/esquema.json`, com número de versão. **Nós**: bancada, comando, campo,
entrada, motor, saída, erro, teste, estilo e decisão. **Ligações**: abre, usa, produz, irmão, testado por e
decidido em. Mudou o formato, sobe a versão, e o mapa antigo é refeito.

## Levar para outro programa

1. Copie `scripts/mapa/` sem `adaptador_fenkra.py`.
2. Crie `docs/mapa/projeto.json` com nome, adaptador e fontes. O modelo está em `scripts/mapa/exemplo/`.
3. Escreva o adaptador com duas funções: `registrados`, a lista de comandos, e `coletar`, que devolve o
   mapa. O do exemplo lê um programa Python em cerca de 70 linhas.
4. Rode `gerar --aceitar-pendentes` e escreva as fichas dos comandos mais usados.

## No Fenkra

O adaptador parte das barras (`toolbar.rs`), segue a ação até o tipo no documento, o painel, o contrato de
entradas, o recálculo e o kernel. Papel de estilo é lido das marcas `// estilo: papel` e de `theme.rs`. A
função achada só pelo módulo que o comando abre vem marcada; confira antes de confiar. Os mapas de
[comandos/](comandos/) e o [grafo](grafo-do-fenkra.md) continuam sendo a análise de paridade e de
arquitetura; para achar função, linha e irmão, vale este mapa.

Testes: `python -I scripts/mapa/testes.py`.
