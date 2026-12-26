# ADR 0148: recursos de chapa que seguem o contorno da alma

- **Situação:** aceita
- **Data:** 2026-12-26
- **Itens:** B625, B488

## Contexto

Uma nervura tem furos de alívio cujo diâmetro acompanha a altura da alma e rebaixos onde o reforçador passa
pela borda. Feitos um a um, param de servir quando o perfil muda, e o recorte que atravessa a dobra saía
diferente na peça dobrada e na planificada.

## Decisão

1. **Medir no esboço da parede de base.** O contorno da alma é o mesmo nos dois estados da chapa. Medir no
   corpo daria um valor na dobrada e outro na planificada, onde a aba está no mesmo plano.
2. **Opção dos comandos que já existem.** A série é uma opção do furo flangeado e a passagem é um modo do
   recorte. Não há comando novo: herdam árvore, painel, inverter, salvar e desfazer.
3. **Recorte que toca a dobra nasce plano.** A passagem e o alívio de canto são feitos na chapa plana e levados
   pelo arco com a conta que já servia aos recortes desenhados na planificada.
4. **Pré-furo por volume constante.** Na planificada o furo com colar vira o furo menor que daria o material do
   colar, com a espessura mantida. É geometria, não é valor de norma, e o painel diz que é uma estimativa.

## Alternativas

- Comando próprio de painel, com furos, rebaixos e estampos juntos: um painel grande e um erro num furo
  derrubaria tudo.
- Fórmulas em cada furo: exige que a pessoa escreva a altura da alma em cada posição.

## Consequências

- A série e a passagem pedem parede de base feita de um esboço. Chapa convertida de sólido recebe um erro que
  explica isso.
- O furo flangeado avulso continua com o colar na planificada, como antes.
- O desvio em Z automático no cruzamento com outra peça fica para depois: hoje o joggle já aceita um plano como
  posição, mas a pessoa ainda escolhe o plano.
