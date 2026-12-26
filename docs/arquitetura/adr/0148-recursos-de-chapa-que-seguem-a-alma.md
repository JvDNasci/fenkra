# ADR 0148: recursos de chapa que seguem o contorno da alma

- **Situação:** aceita
- **Data:** 2026-12-26
- **Itens:** B625, B488

## Contexto

Uma nervura tem furos de alívio cujo diâmetro acompanha a altura da alma e rebaixos onde o reforçador passa
pela borda. Feitos um a um, param de servir quando o perfil muda, e o recorte que atravessa a dobra saía
diferente na peça dobrada e na planificada.

## Decisão

1. **A passagem mede no esboço da parede de base.** O contorno da alma é o mesmo nos dois estados da chapa. Medir
   no corpo daria outra borda na planificada, onde a aba está no mesmo plano.
2. **Opção dos comandos que já existem.** A passagem é um modo do recorte. Não há comando novo: herda árvore,
   painel, inverter, salvar e desfazer.
3. **Recorte que toca a dobra nasce plano.** A passagem e o alívio de canto são feitos na chapa plana e levados
   pelo arco com a conta que já servia aos recortes desenhados na planificada.
4. **Uma série só de furos flangeados.** A regra e a conta são as do ADR 0151 (`SerieAlivio`). Este item acrescenta
   a posição por sketch: com um sketch no lugar do clique, a linha reta dele dá o eixo, o começo e o fim da série.
   O diâmetro sai da mesma conta.

## Alternativas

- Comando próprio de painel, com furos, rebaixos e estampos juntos: um painel grande e um erro num furo
  derrubaria tudo.
- Fórmulas em cada furo: exige que a pessoa escreva a altura da alma em cada posição.

## Consequências

- A passagem pede parede de base feita de um esboço. Chapa convertida de sólido recebe um erro que explica isso.
- O furo flangeado, avulso ou em série, mantém o colar na planificada.
- O desvio em Z automático no cruzamento com outra peça fica para depois: hoje o joggle já aceita um plano como
  posição, mas a pessoa ainda escolhe o plano.
