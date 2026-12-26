# Plano dos indicadores: esforço e retorno

Pedido de 26/12/2026: melhorar os indicadores do Fenkra diante de outros CADs, na ordem do maior retorno, e
melhorar o motor geométrico para entregar filetes melhores.

As primeiras notas (0 a 10) foram estimativa sem medição. Enquanto um indicador não tiver medida, ele aparece como
"não medido". Nota de outro programa só entra com o mesmo caso rodado nele, com versão, data e arquivo.

## Como medir

| Indicador | Medida | Fonte |
|---|---|---|
| Variedade | comandos com as cinco provas do critério de lançamento sobre o total | `lancamento.md`, checklist |
| Confiabilidade | sólidos inválidos, travamentos e respostas "ok" falsas por mil operações | banco de peças e projetos reais |
| Filete | % de casos resolvidos, % válidos, desvio de raio e de tangência, tempo | banco de filetes |
| Superfícies | % de casos com G1 e G2 dentro da tolerância | banco de superfícies |
| Montagem grande | tempo de abrir, quadros por segundo e memória com 100, 1.000 e 5.000 peças | medidor de quadros |
| Desenho | cotas e vistas certas nas folhas de prova, conferidas com o 3D | provas de ponta a ponta |
| Fluxo | cliques, tempo e erros para fazer as mesmas cinco peças | roteiros de mouse e pessoas de fora |
| Automação | % dos comandos que também rodam por linha de comando e MCP | tabela gerada do código |

O banco roda igual em cada versão e grava o histórico, para comparar o Fenkra com ele mesmo. Software livre roda os
mesmos arquivos por script; nos demais, a pessoa roda à mão se tiver licença.

## Ordem por esforço e retorno

| Ordem | Trabalho | Esforço | Retorno | Ajuda |
|---|---|---|---|---|
| 1 | Banco de filetes e de peças, com número de partida | pequeno | alto | tudo |
| 2 | Uma caixa de seleção para qualquer geometria | médio | alto | fluxo, chapa, superfície |
| 3 | Fluxo único dos comandos | médio | alto | fluxo |
| 4 | Filete em camadas, etapas A e B abaixo | médio | alto | filete, chapa, sólidos |
| 5 | Projetos reais do início ao fim | médio | alto | confiabilidade |
| 6 | Filete próprio, etapa C | grande | alto | filete, superfície, moldes |
| 7 | Montagem grande: carregar sob demanda e medir | médio | médio | montagem |
| 8 | Continuidade G2 com a vizinha | grande | médio | superfície, filete |

## Motor de filete

Continua o OpenCASCADE como base (ADR 0001). O Fenkra acrescenta camadas, sem reescrever o motor inteiro.

- **A. Preparar e insistir.** Antes do filete: unir faces iguais, tirar arestas minúsculas, acertar tolerância. Se
  falhar: outra ordem das arestas, por grupos, raio aproximado por dentro. Só vale resultado válido, com raio e volume
  conferidos; o que mudou é dito à pessoa.
- **B. Casos exatos.** Plano com plano, plano com cilindro, cilindro coaxial e plano com cone têm solução exata
  (cilindro ou toro). Construir direto evita a aproximação e cobre muita peça mecânica e de chapa.
- **C. Esfera que rola.** Para faces quaisquer, inclusive as que não se tocam: afastar as duas faces pelo raio,
  cruzar os afastamentos para achar o caminho do centro, projetar o centro nas faces para achar as linhas de contato,
  varrer o arco entre elas, aparar, fechar as pontas e costurar. Serve a sólido, superfície e canto de chapa.
- **D. Cantos e G2.** Encontro de três ou mais filetes e perfil de curvatura contínua. É a parte mais difícil e fica
  por último.

Cada etapa só entra se o banco mostrar melhora sem estragar caso que já passava. A curva resolvida por C aparece como
"Experimental" até passar no banco inteiro.

### Banco de filetes

Partida de 100 casos feitos em código, com resposta por conta à mão quando existir: aresta reta e curva, côncava e
convexa, raio perto do limite, cantos de 3 a 6 arestas, filete que engole face, faces sem aresta comum, chapa dobrada,
superfície livre e peças que já falharam. Cada caso guarda: resolveu, válido, raio medido, tangência, volume e tempo.
