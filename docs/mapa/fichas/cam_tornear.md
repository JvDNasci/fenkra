# Torneamento
comando: cam_tornear
conferida: campos=b204e2 motor=96c30d textos=c2a0fd
irmaos:
decisoes: 0126 0114

## Para que serve
Tornear uma peça redonda por fora: facear, desbastar, acabar, abrir canal e rosca.

## Como pensar
A peça gira e a ferramenta segue o contorno. O programa lê o contorno do modelo sozinho; você diz de que lado fica a ponta livre, a barra e quanto a castanha segura. O zero é o centro da ponta livre. Furos e partes não redondas não saem no torno: aparece um aviso com o volume. O G-code ainda não foi testado em máquina: primeiro rode sem material.

## Passos
1. Clique em Torneamento e confira ponta livre, barra e castanha. 2. Em Operações, crie a sequência comum. 3. Acrescente canal e rosca, se houver; a rosca pede a face cilíndrica. 4. Calcule, veja a simulação e grave o G-code.

## Quando dá errado
"A ferramenta bate na castanha": aumente a barra atrás da peça ou segure menos. "Sobram … mm³ sobre a peça": falta canal ou uma pastilha que desça mais. "O canal de … mm é mais estreito que a lâmina": use lâmina mais fina. "Sem eixo de torno": a peça não tem cilindro nessa direção; troque a ponta livre.
