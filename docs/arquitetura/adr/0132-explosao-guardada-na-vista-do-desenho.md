# ADR 0132: explosão guardada na vista do desenho

- **Situação:** aceita
- **Data:** 2026-12-25
- **Itens:** B498

## Contexto

A vista explodida do desenho dependia de um estado de exibição salvo na montagem. Quem só queria uma folha
explicativa tinha de mexer no arquivo da montagem, e mudar a explosão lá mudava a folha.

## Decisão

1. **A explosão mora na fonte da vista.** O campo `display_state` guarda o nome de um estado da montagem ou,
   começando por `desenho:`, a explosão por extenso com o nome do estado de base. A fonte já é a chave do
   cache, do pedido à thread de projeção e da cópia da vista, então todos percebem a mudança.
2. **A mesma conta da montagem.** Os passos são os de `fenkra_montagem::display`, com os centros medidos na
   hora. Peça que muda de forma muda as linhas sozinha.
3. **Copiar, não ligar.** Começar por uma explosão da montagem faz uma cópia. Quem quer a ligação continua
   escolhendo o estado de exibição pelo nome.
4. **Balões olham a vista.** As pontas saem da montagem como a vista a mostra.

## Alternativas

- Campo novo na fonte: mais explícito, mas a fonte é montada por extenso em dezenas de lugares, e cada um
  teria de mudar junto.
- Lista de explosões no desenho, citada por nome: exigiria levar a lista à thread e às chaves de cache.

## Consequências

- Versão antiga do programa lê o campo como um nome desconhecido e mostra a montagem como está.
- Cada vista tem a sua explosão: a projetada criada depois leva uma cópia, e as duas passam a ser editadas à
  parte.
- Ainda não há alça na folha para arrastar a peça: a distância é digitada ou arrastada no campo.
