# Medir
comando: medir
conferida: campos=da39a3 motor=ee05f7 textos=fb36a3
decisoes: 0010

## Para que serve
Ler tamanho, distância e ângulo no modelo, sem mudar a peça.

## Como pensar
É um paquímetro. Não entra na história da peça e nunca comanda a geometria. Manter medida guarda a leitura na árvore, e ela se refaz quando a peça muda. Para mandar no tamanho, use cota ou parâmetro.

## Passos
1. Clique num elemento para ver o tamanho dele. 2. Clique em dois para ver distância e ângulo. 3. Marque Manter medida se quiser acompanhar.

## Quando dá errado
Medida órfã, com alerta: a face medida sumiu, escolha outra. Distância entre faces é a mínima; para o prolongamento, ligue plano e reta ilimitados.
