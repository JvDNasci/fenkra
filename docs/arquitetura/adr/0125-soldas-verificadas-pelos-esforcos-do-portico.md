# ADR 0125: soldas verificadas pelos esforços do pórtico (B631)

Data: 2026-12-25. Estado: aceita. Item: B631.

## Contexto

A análise estrutural não olhava a solda: o pórtico trata todo nó como rígido, e o assistente de ligações só confere
o cordão de alguns tipos, com esforço digitado. A pessoa podia ler "barra aprovada" sem saber nada do cordão.

## Decisão

1. **O caminho da carga sai da geometria, não de um campo.** Um ponto sob cada perna do cordão diz quais peças ele une.
   A barra que chega de topo é a que tem a perna correndo para dentro dela em todo o contorno. Chapa no caminho repassa
   o esforço ao cordão seguinte.
2. **Um grupo por ponta de barra.** Os cordões da mesma ponta trabalham juntos. O esforço é o do pórtico no corte à
   altura do centro do grupo, levado a esse centro.
3. **Método elástico no espaço**: `q = F/L + θ × r`. Uma só conta serve para contorno fechado, aberto, intermitente e em
   vários planos, e a soma do cordão devolve o esforço.
4. **Três estados, sem silêncio**: verificada, reprovada ou NÃO VERIFICADA com o motivo. Sem apoio, sem carga, barra
   curva, seção não calculada, cordão entre duas chapas, chapa em duas barras contínuas, ponta solta e linha que não
   chega ao eixo da outra barra caem no terceiro. Nada é arredondado para "aprovado".
5. **Nada é gravado do resultado.** A conta refaz sempre a partir da peça. Só a articulação das pontas é dado novo, numa
   propriedade da peça; sem ela tudo é rígido, e o arquivo antigo abre e grava igual.
6. **O pórtico usa a linha guia inteira**, sem o recuo que a placa de topo e a cantoneira dão na ponta da viga. Com o
   recuo a viga não chegava ao pilar e a análise a via solta.
7. **Parede do tubo que recebe outro tubo: só aviso.** Não achamos fórmula em fonte que pudéssemos conferir.

## Consequências

- As cargas entram como foram digitadas. Quem majora é a pessoa, e o texto diz isso.
- O cordão de reforço ao lado do contorno da ponta fica sem verificação, e o contorno leva a força inteira.
- O nó rígido não vê a flexão da parede do tubo. No ensaio com sólidos do pórtico em L, o deslocamento real passou do
  calculado em até 33 % com parede de 4 mm e em cerca de 3 % com parede de 8 mm. O programa avisa, mas não corrige.
- Quem monta o modelo de outro jeito (a plataforma, por exemplo) chama `st_verifica_solda::verificar` com o pórtico dele.
- Fadiga, tensão residual, defeito de execução e solda de penetração ficam fora.
- B627: a emenda pronta só pela alma (sem as chapas de mesa) entra como as duas pontas articuladas, no
  pórtico guardado e na análise da linha de comando. As linhas unidas por emenda têm a flecha medida de
  apoio a apoio. Com chapas de mesa a emenda conta como contínua; a rigidez dela não é calculada.

