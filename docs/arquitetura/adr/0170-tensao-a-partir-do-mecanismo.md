# ADR 0170: tensão na peça com as forças do mecanismo

- **Situação:** aceita
- **Data:** 2026-12-26
- **Itens:** B675

## Contexto

A simulação do mecanismo dá a força em cada junta, e o cálculo de tensão pede cargas digitadas. Passar uma para o
outro à mão perde as forças de inércia, erra a direção no instante pior e não diz nada sobre a batida.

## Decisão

1. **A peça é calculada em equilíbrio no instante escolhido.** Entram as forças das juntas, dos contatos, o peso e a
   inércia (aceleração e rotação). A junta mais carregada vira a fixação, e a reação que o cálculo devolve tem de ser
   igual à do mecanismo. A diferença sai no resultado: é a prova de que nada se perdeu no caminho.
2. **Dois tipos de caso:** o instante de maior carga do movimento e uma pancada por contato ou fim de curso.
3. **Pancada pela energia, não pela força do passo.** Entre peças rígidas a batida é um impulso, e a força depende do
   passo da conta. A peça absorve deformando a energia que o choque tirou: as forças do passo são multiplicadas por
   √(energia do choque ÷ energia de deformação com essas forças).
4. **Força de junta entra pela face redonda do furo ou do eixo.** Sem face redonda ali, entra pela face mais próxima, e o
   resultado avisa.
5. **Parede fina:** se a malha não cabe, o elemento cresce até caber. Elemento maior que a parede gera aviso.

## Conferência

Barra que cai girando: momento e reação da teoria. Barra que bate de ponta: F = v·√(3·m·E·A/L), com 7% de diferença.
Pancada no fim de curso: a energia guardada é m·g·h.

## Limites

- As outras peças contam como rígidas, então a pancada sai maior que a real quando elas também cedem.
- Uma peça por vez, material elástico, sem fadiga automática.
- É pré-dimensionamento: quem aprova é o engenheiro.
