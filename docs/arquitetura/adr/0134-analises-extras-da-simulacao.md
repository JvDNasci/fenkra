# ADR 0134: flambagem, fadiga, contato com a base, forma mais leve e ponte para o CalculiX

Data: 2026-12-25. Estado: proposta (B160, B133, B132).

## Contexto

O motor interno (ADR 0116) resolve uma peça, em regime linear. Faltava dizer se ela flamba, se cansa, onde sobra
material e o que acontece além do escoamento.

## Decisão

1. **Uma montagem só.** `Interno::com_passo` monta o sistema e entrega a quem resolve. Flambagem, contato e
   otimização entram ali; o cálculo comum passa pelo mesmo caminho.
2. **Flambagem linear**: `(K + λKσ)φ = 0` por Lanczos no produto interno de `K`. Modo cuja carga crítica pediria
   mais de 20 % de deformação é descartado: é efeito local da borda do engaste, não flambagem.
3. **Contato**: face que só encosta em base rígida, lisa e sem folga, por conjunto ativo nos pontos de integração.
   É a menor fatia com resposta à mão. Contato entre peças e atrito ficam fora.
4. **Fadiga**: curva S-N digitada, reta em log-log, média por Goodman com a ruptura digitada e dano de Miner. O
   Fenkra não traz curva. Acima do primeiro ponto não há dado, e o ponto conta como falha.
5. **Forma mais leve**: SIMP com expoente 3, filtro de densidade e critério de ótimo. Faces presas e carregadas não
   somem. A saída é malha para modelar por cima, e a tela diz "Experimental".
6. **CalculiX** roda em processo separado e não vem junto (é GPL). Sem ele, a tela avisa e grava o `.inp`. O não
   linear (escoamento sem endurecer, deformação grande) só existe por essa ponte.
7. Os resultados vivem na sessão, presos à identidade do modelo. No arquivo entram só os dados digitados.

## Conferência

| Caso | À mão | Limite |
|---|---|---|
| Coluna em balanço 200 × 10 × 20 mm | 20 529 N | 3 % |
| Coluna engastada e apoiada 400 × 10 × 20 mm | 41 926 N | 3 % |
| Tira que descola da base | 0,20736 mm | 5 % |

Os três rodam na tela "Quanto este cálculo erra?". A otimização é conferida por volume, simetria e rigidez; a
fadiga, por contas à mão nos testes.

## Limites

- A ponte foi escrita sem o CalculiX instalado: falta rodar o teste que o chama.
- A malha enviada é em degraus: face curva ou inclinada sai aproximada.
- Flambagem, forma e CalculiX recusam estudo com face que só encosta.
