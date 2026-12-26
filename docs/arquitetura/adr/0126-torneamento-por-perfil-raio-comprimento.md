# ADR 0126: torneamento por perfil raio × comprimento

Data: 2026-12-25. Estado: proposta (B587, primeira fatia).

## Contexto

O ADR 0114 deixou previsto que o torno trocaria o mapa de alturas por um perfil. O escopo aqui é torno de dois
eixos, contorno externo, uma fixação: facear, desbastar, acabar, abrir canal e rosca.

## Decisão

1. **Mesmo caminho do ADR 0114**: o G-code escrito é lido de volta por um interpretador próprio, e só o texto
   lido é simulado e conferido. `fenkra_cam::torno` é separado da fresa: o plano, o X em diâmetro e a
   rosca mudam o sentido das mesmas letras.
2. **A peça vira um perfil externo** `raio(z)`, tirado da malha girada para o eixo do torno. Furo, rasgo e face
   plana não aparecem nele: o volume que falta é avisado em cm³ e fica para outra operação.
3. **A barra é uma lista de raios** ao longo do eixo. A cada movimento a forma da pastilha (ponta redonda com
   ângulo de descida, lâmina reta ou V de 60°) baixa os raios. Volume é soma de discos.
4. **O caminho já desconta a ponta redonda** pelo deslocamento do contorno (`clipper2-rust`). O programa não usa
   G41 nem G42, que variam de máquina para máquina.
5. **A sombra da pastilha limita a descida.** O que o desbaste não alcança por causa do ângulo da aresta de trás
   fica para o canal, e a comparação mostra a sobra.
6. **Dados em `Cam::torno`**, com `serde default`: peça antiga abre igual e uma peça pode ter fresa e torno.

## Consequências e limites

- Fora desta fatia: furo e contorno interno, corte da barra, contraponta, vira da peça, velocidade de corte
  constante (G96), eixo C e fresa no torno.
- A castanha é um cilindro; o corpo da torre e o do porta-ferramenta não são conferidos, só o alcance da lâmina.
- O tempo não conta aceleração nem troca de ferramenta.
- Nenhum programa foi testado em máquina: o aviso continua na tela e no arquivo.
