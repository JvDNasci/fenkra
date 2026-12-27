# ADR 0169: pessoa que usa o projeto, do roteiro à página

- **Situação:** proposta (motor testado em Rust e pela conexão com IA na plataforma; no aplicativo a animação foi vista em fotos, com a porta se movendo)
- **Data:** 2026-12-26
- **Itens:** B676

## Contexto

O manequim da montagem (ADR 0135) tem postura, avaliação e quadros gravados à mão. Para saber se dá para subir numa
plataforma, abrir a porta, trabalhar e descer, a pessoa teria de posar dezenas de quadros, e entre dois quadros o pé
escorregava e a mão saía do corrimão, porque o que se interpolava eram os ângulos.

## Decisão

1. **Roteiro de ações, não de quadros.** Andar, virar, subir, descer, abrir e soltar a porta, apoiar, alcançar, agachar,
   ajoelhar, inclinar e esperar. Cada ação escreve no tempo onde o pé pisa, para onde vai o centro de massa e o que a
   mão segura.
2. **Conta direta, 30 vezes por segundo.** A perna sai do pé plantado e o braço sai da mão presa, pela geometria de dois
   segmentos. O quadril anda até o centro de massa cair no lugar pedido. Nada é procurado por tentativa entre quadros.
   Os quadros gravados são tão juntos que a interpolação entre eles não desfaz o apoio.
3. **As peças vão junto pelas juntas da montagem.** A animação guarda trilhas (junta, grau, valor no tempo). O
   solucionador da montagem põe a porta em cada valor; a mão segue o ponto da porta, e não o contrário.
4. **As posições da sequência nunca são gravadas nas peças.** O aplicativo mostra a porta aberta no instante do cursor e a
   devolve antes de salvar, desfazer ou mexer no manequim. Resolver a montagem em cada instante leva segundos: a conta
   roda em outra thread, e o relógio da animação espera por ela. Antes a tela parava com a pessoa diante da porta.
5. **O corpo entra na conferência como cápsulas, e as peças como malha.** Saem choque, menor folga, alcance, equilíbrio e
   as notas RULA e REBA por ação, em três corpos: mulher do percentil 5, homem do 50 e homem do 95.
6. **A mão solta o corrimão antes de mentir.** Quando o tubo passa rente ao ombro, o cotovelo não dobra o bastante: a mão
   pega mais adiante e, se nem assim o braço dá conta, solta e pega de novo depois. O critério é a mão a mais de 0,5 mm do
   tubo ou o cotovelo a mais de 45 mm do lugar anterior num quadro. A mão
   também solta quando o braço entraria no tubo que ela segura. Pegada com menos de 0,6 s é descartada. O
   cotovelo fica para dentro do tubo, na frente do corpo; aberto para fora, o braço atravessava o próprio corrimão. Nos
   degraus os pés pisam a 55 mm da linha do meio, para o quadril balançar menos.
7. **Peso para fora só vale com os dois pés no chão.** No meio de um passo o corpo passa de um apoio ao outro, e isso não é
   desequilíbrio.
8. **Um comando só**, `simular_pessoa`, na sessão, no CLI e na conexão com IA. Grava o manequim com a animação na
   montagem e uma página HTML que abre sem internet.

## Conferência

- `ergonomia/roteiro_tests.rs`: escorregão do pé, mão no corrimão, limite das juntas, equilíbrio e joelho no chão em três
  corpos; cotovelo e mão sem salto de um quadro para o outro; braço fora do corrimão; animação guardada contra o movimento; descida de frente; mensagens de erro.
- `crates/fenkra-cli/src/montagem/pessoa.rs`: roteiro em JSON que vira manequim com animação e porta.
- `ergonomia_ui.rs`: a porta anda com o instante e volta ao lugar.

## Limites

- É triagem de projeto, não laudo. Não substitui a análise com a pessoa real nem a norma da máquina.
- Não calcula esforço nos músculos nem a força da mão na porta. Quem dá a curva da porta que fecha sozinha é a simulação
  com forças (ADR 0166).
- A pessoa não desvia sozinha: o caminho é o do roteiro, e o choque aparece na conferência.
- O corpo é medido a cada 25 mm e 10 vezes por segundo: uma ponta fina pode passar entre dois pontos.
- Com um pé no ar o equilíbrio não é julgado, nem na escada.
- O ritmo, os tempos, os 50 mm de aperto e os 5 mm de tolerância são critério do Fenkra, sem fonte.
- A página sai em português.
