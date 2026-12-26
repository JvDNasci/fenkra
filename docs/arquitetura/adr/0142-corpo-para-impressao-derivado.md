# ADR 0142: corpo para impressão derivado, sem mudar o projeto

- **Situação:** proposta (escrita sem compilar; os testes rodam na build da leva 3)
- **Data:** 2026-12-26
- **Itens:** B164, B172, B166, B165, B120, B177

## Contexto

A peça que sai boa da impressora nem sempre tem as medidas do projeto: o furo fecha, o material encolhe, a peça não cabe
na mesa. Mudar o modelo por causa disso estraga o desenho, a montagem e a usinagem da mesma peça.

## Decisão

1. **O documento guarda só a receita** (`Document.impressao`). A peça derivada é refeita dela, nunca gravada, e não
   aparece na árvore. Arquivo antigo abre sem o campo.
2. **O Fenkra analisa e prepara; não fatia, não faz suporte e não fala com a impressora.** O fatiador da pessoa faz isso.
3. **Um painel só.** As telas são seções do Preparar impressão que já existia, e não uma bancada nova: os seis itens
   respondem à mesma pergunta, sobre a mesma peça.
4. **Tudo em malha.** Corpo importado e sólido passam pelo mesmo caminho, e o arquivo de saída é malha.
5. **Ordem fixa:** cortes, posição na mesa, furos, miolo, contração. O corte vem antes porque cada parte deita do seu
   jeito; a gota depende da posição; a contração cresce tudo, inclusive as folgas, que assim saem na medida.
6. **O miolo é calculado pelo vazio.** A superfície de fora continua a da peça e só a de dentro sai da grade. O volume é
   o da malha pronta, e a fração mostrada é a medida.
7. **A conta roda em outra thread**, com etapa, progresso e cancelar. Mudou um campo, a conta em curso é largada.
8. **Os limites são sugestões** e nenhum é apresentado como norma.

## Consequências e limites

- Furo redondo é reconhecido na malha. Furo que termina em arredondamento não é, e o painel avisa.
- Os cortes valem para todos os corpos por onde o plano passa.
- Uma peça dividida, compensada ou leve sai numa cor só.
- **Experimental:** o miolo leve, porque a resistência não é calculada, e o 3MF de vigas, porque nenhum fatiador foi
  testado com ele. A mesma peça sempre pode sair em triângulos.
- A espessura da parede do giroide, do Schwarz-P e do diamante é aproximada.
- A grade tem teto de seis milhões de pontos; acima disso o painel pede célula maior.

## Fontes

Em [procedencia.md](../procedencia.md), seção do corpo para impressão.
