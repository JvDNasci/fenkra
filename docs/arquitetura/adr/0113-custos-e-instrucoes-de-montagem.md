# ADR 0113: custos fora do documento e instruções de montagem dentro dele

Data: 2026-12-25. Estado: aceita (B118 e etapa 1 do B124, primeira versão).

## Contexto

O custo precisa de quantidades, que são do modelo 3D, e de preços, que são da empresa. As instruções de
montagem precisam de passos escritos por uma pessoa, presos a componentes que mudam. As duas coisas saem do
mesmo lugar (a montagem) e têm donos diferentes.

## Decisão

1. **Preço não vai no arquivo da peça.** O modelo de custo é um JSON próprio, em
   `%APPDATA%/Fenkra/custos/modelo.json`, com formato e revisão. Quem manda o projeto a um fornecedor não
   manda os preços junto. Cada gravação que muda algo sobe a revisão e guarda a anterior ao lado.
2. **Dinheiro é inteiro.** `Valor` guarda centavos e `Taxa` guarda décimos de milésimo da moeda, os dois em
   `i64`. Cada parcela arredonda uma vez e o total é soma de inteiros, igual à soma das linhas que a pessoa
   vê. O total é o mesmo nos três níveis da lista de peças.
3. **Pendente não é zero.** Falta de material, de preço, de processo ou de medida vira uma pendência com
   nome, e o custo da peça, da linha e da montagem fica sem valor (`None`) até ela sumir.
4. **Preço de fábrica é exemplo.** Ele é um número redondo, marcado `exemplo`, e o painel, a lista e o CSV
   avisam enquanto houver um. Editar ou confirmar o número tira a marca.
5. **A conta mora em `fenkra-custos`**, sem interface e sem OpenCASCADE. Quem levanta as quantidades é
   `fenkra-montagem::custo`, a partir do recompute, da planificada e da lista de corte.
6. **As instruções vão no `.fka`** (`Assembly::instrucoes`, `serde(default)`, fora do arquivo quando vazias).
   O passo guarda o Id do componente, que nunca é reaproveitado, e o último nome dele, para dizer qual peça
   sumiu. Lista do passo, avisos e afastamento são calculados na hora, nunca gravados.
7. **Figuras rasterizadas por software** em `fenkra-pacote`, sem GPU, para a página sair igual com ou sem
   janela. A página é um HTML só, com as imagens dentro, sem script, com o texto da pessoa escapado.

## Consequências

- O mesmo arquivo de montagem mostra custos diferentes em dois computadores, conforme o modelo de cada um.
  O CSV cita nome e revisão do modelo.
- Furo de chapa conta no corte, não em furação; metal de solda não é matéria-prima.

## Pendente

- Modelo de custo compartilhado pela equipe e histórico de custo por revisão da peça.
- Tempo de usinagem, tratamento e pintura por área.
- Figura em linhas (HLR), PDF direto e vídeo do passo a passo.
