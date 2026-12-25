# Snap-fit
comando: pl_snap
conferida: campos=da39a3 motor=b689f1 textos=b4b96e

## Para que serve
Criar trava de encaixe em balanço (viga com gancho) em peça plástica.

## Como pensar
Cada linha do sketch vira uma viga; o comprimento da linha é a largura da trava. Espessura e filete da raiz seguem a regra plástica, e a deformação na raiz é comparada com a admissível do material.

## Passos
1. Faça um sketch com uma linha onde a viga nasce. 2. Chame Snap-fit e escolha o sketch, o lado do plano e o lado do gancho. 3. Diga comprimento, altura do gancho e comprimento do gancho. 4. Informe a deformação admissível.

## Quando dá errado
Aviso de deformação na raiz acima da admissível: alongue ou afine a viga, ou diminua o gancho. Sketch sem linha não gera trava. "o gancho precisa ser mais curto que a viga": reduza o comprimento do gancho.
