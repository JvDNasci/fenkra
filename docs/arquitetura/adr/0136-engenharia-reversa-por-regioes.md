# ADR 0136: engenharia reversa por regiões da malha

Data: 2026-12-25. Estado: proposta (B158 e B175, primeira fatia).

## Contexto

O programa já lia, reparava, decimava e comparava malhas, e reconhecia formas em STL limpo (B169). Faltava o
caminho da peça medida: nuvem ou malha com ruído, fora de posição, que precisa virar geometria exata.

## Decisão

1. **Nuvem é uma `Malha` sem triângulos.** Mora no documento e é gravada como as outras. Quem precisa de
   superfície confere `tris`; as exportações pulam a nuvem. No 3D cada ponto é uma pedrinha de quatro faces.
2. **Limpar, reduzir e mover são comandos da árvore** (`MeshOpKind::Nuvem` e `Mover`). A matriz do
   alinhamento fica gravada: recalcular a peça não refaz o encaixe, e o resultado não muda sozinho.
3. **O encaixe é ponto a plano**, com 10 % dos pares mais afastados fora da conta e giro limitado por volta. Ele
   só acha a posição próxima: longe dela, os três pares de pontos vêm antes.
4. **Regiões por crescimento** sobre triângulos vizinhos ou pontos vizinhos, com normal suavizada. A diferença
   de curvatura é opcional e separa o plano do cilindro tangente.
5. **Ajuste por mínimos quadrados da distância exata**, com descarte de quem foge da mediana. O desvio máximo
   mostrado conta também os descartados. No automático vence a forma mais simples que erra quase o mesmo.
6. **O resultado é geometria comum**: plano, cilindro, cone, esfera, eixo, centro ou esboço, com números
   editáveis. Não fica preso à malha; ajustar de novo cria outro elemento.
7. **Região orgânica vira B-spline bicúbica** lida como altura sobre um plano. A grade de polos cresce até o
   desvio caber na tolerância; se nem a maior couber, a superfície é recusada com o menor desvio obtido.

## Consequências e limites

- A nuvem não vira malha triangulada. Seção e corte pedem uma malha.
- A posição é medida em milímetros; o arquivo não diz a unidade.
- Toro não é ajustado. Arco com menos de 40° avisa que o raio é pouco confiável.
- A superfície livre sai aberta, um pouco maior que a região, sem aparo e sem continuidade com a vizinha. Região
  que dá a volta em si mesma é recusada: tem de ser dividida.
- As contas rodam na própria janela: malha acima de 400 mil itens pede redução antes.
