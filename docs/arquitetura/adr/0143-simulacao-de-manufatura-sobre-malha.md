# ADR 0143: simulação de manufatura: biblioteca em JSON e colisão sobre malha, por amostragem

Data: 2026-12-26. Estado: decisões em código: 1 e 2 (B171), 3 a 5 (B167) e 6 e 7 (B168). Dobra em 3D,
tocha e caminho de montagem são Experimentais.

## Contexto

A dobra, a solda e a montagem têm a mesma pergunta: a ferramenta e a peça passam sem bater? Já existiam a sequência
de dobra em seção (B173), o cone da tocha (B174), os passos das instruções de montagem (B124) e a explosão. Faltavam
uma biblioteca única de ferramentas, a dobra com a peça inteira em 3D e a conferência do caminho de montagem.

## Decisão

1. **Uma biblioteca de máquinas e ferramentas**, em `fenkra_core::ferramental`: um arquivo JSON da pessoa, com o
   mesmo formato do de fábrica. `esquema` recusa arquivo mais novo que o programa; `revisao` sobe a cada gravação e a
   anterior fica em `historico/`. As ferramentas de usinagem seguem na biblioteca delas.
2. **Item de fábrica é sugestão**, sem marca e sem fonte, e a tela diz isso até a pessoa conferir as medidas.
3. **Nada de comando repetido.** A dobra em 3D entra na janela Fabricação da chapa; a tocha, no painel do cordão; o
   caminho e o aperto, no passo das instruções de montagem.
4. **A colisão usa malha e BVH**, fora da janela e com cancelamento. É amostragem: confere posições, não
   o volume varrido contínuo, e a tela mostra de quanto em quanto.
5. **A chapa em dobra é desenhada sem o raio**: a planificada é cortada nas linhas de dobra e cada pedaço gira em
   torno da linha. A seção do B173 continua dona do ângulo, da aba mínima e do retorno.
6. **No caminho de montagem, bate quem tem volume comum.** Quando as malhas se cruzam, a booleana de malha mede o volume;
   até 1 mm³ é contato, para um pino no furo não contar como batida. Quem já se atravessa montado aparece com um aviso
   e só é acusado se o volume crescer. O plano era encolher a peça; medir o volume não muda a forma dela.
7. **Montar é desmontar ao contrário.** O caminho é um só; a conferência vale para os dois sentidos.

## Consequências

- Um obstáculo mais fino que o passo pode ficar entre duas posições. Diminuir o passo resolve e demora mais.
- Ficam para depois: planejamento automático de caminho, pinça de ponto, puncionadeira, acesso de fresa e manequim.
