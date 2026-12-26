# De onde cada comando pode nascer

Regra (ADR 0157): o campo de perfil, linha ou ponto aceita um esboço **ou** qualquer geometria da peça. O que
não existe ainda é criado em "Criar aqui", dentro do comando. O elemento é associativo: segue o modelo.

## Origens aceitas pela caixa comum

| Origem | Como escolher | Vira |
|---|---|---|
| Esboço ou domínio | clique na curva, na árvore ou lista ✎ | perfil, linha ou pontos |
| Aresta (uma, ou várias com Shift) | clique no 3D | curva copiada que segue a aresta |
| Curva 3D, curva combinada, por pontos | clique no 3D ou na árvore | ela mesma |
| Eixo da origem | clique no 3D ou na árvore | linha de 1000 mm |
| Plano com face | Criar aqui | linha |
| Plano com corpo | Criar aqui | contorno (o mais perto do clique) |
| Projeção de curva num plano | Criar aqui | linha ou contorno |
| Contorno de face plana | Criar aqui | contorno com os furos |
| Ponto de referência | clique no 3D ou na árvore | centro |

## Comando × entrada

"Antes" é o que valia até a alpha.44; "agora" soma ao anterior; "depois" ainda não existe.

| Comando | Usa | Antes | Agora | Depois |
|---|---|---|---|---|
| Extrusão | contorno, ou linha com parede fina | esboço, curva fechada | todas da tabela acima | clique direto na face, sem "Criar aqui" |
| Revolução | contorno e eixo | esboço, curva fechada; eixo por aresta ou face | todas | idem |
| Furo | pontos | esboço, pontos e faces clicados | centro de aresta circular fechada, ponto | centros de todas as bordas de uma face |
| Reforço (nervura) | linhas retas | esboço | aresta, curva, plano com face, projeção | trechos curvos |
| Varredura | contorno e guia | esboço, curva fechada; guia de qualquer curva | todas no perfil | |
| Transição entre seções | contornos | esboço, curva fechada | interseção e projeção já criadas, pela lista ✎ | "Criar aqui" por seção, contorno de face |
| Parede de chapa | contorno | esboço, curva fechada | todas | |
| Dobra por linha | linha | face com dois pontos, esboço | aresta, curva, plano com face, projeção, eixo | várias linhas soltas num comando só |
| Recorte de chapa | contorno | esboço, curva fechada | todas, inclusive borda de furo com folga | |
| Aba por perfil | linha aberta | esboço | aresta, curva, plano com face, projeção | |
| Estampo e furo flangeado | contorno ou pontos | esboço, curva fechada, faces | todas | |
| Aba reta, laço e bainha | aresta da chapa | aresta, face | igual | interseção do plano com a aba como limite |
| Desvio em Z | linha | face com dois pontos, plano | igual | a caixa comum |
| Veneziana | linha | face com dois pontos | igual | a caixa comum |
| Superfícies (extrusão, revolução, varredura) | curvas | esboço, aresta, curva | igual | "Criar aqui" |
| Membro estrutural | curvas | esboço, aresta, curva | igual | "Criar aqui" |

## Limites de hoje

- Curva fora de um plano só não serve de perfil: projete-a. A dobra também pede linha plana.
- Reta sozinha não define plano. Vale a face, o plano ou o esboço de onde ela veio; sem isso, o plano mais deitado
  que a contém. "Inverter" e a direção da extrusão resolvem o resto.
- Interseção com vários contornos usa um só, o mais perto do clique.
- As setas de arrastar da extrusão só aparecem com esboço; com outra origem, a medida é digitada.
- Se o próprio comando apaga a face ou a aresta de origem, o elemento aparece como perdido no fim da árvore, embora o
  comando continue certo.

Fontes: mapa funcional (`docs/mapa`), código dos comandos e comparação interna das bancadas.
