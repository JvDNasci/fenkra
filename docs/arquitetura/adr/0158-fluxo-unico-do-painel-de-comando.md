# ADR 0158: um fluxo só para todo comando

- **Situação:** proposta (escrita sem compilar; os testes rodam na próxima build)
- **Data:** 2026-12-26

## Contexto

O descritor de entradas (ADR 0107) já dizia qual campo era o ativo, mas a pessoa não via a ordem, o Concluir ficava
sempre ligado e um comando sem as entradas podia fechar e ficar "a escolher" na árvore. A dica do que fazer aparecia
só em filete, chanfro e comandos de face. Os grupos da barra não seguiam a ordem do trabalho em duas bancadas.

## Decisão

1. **O padrão mora no componente comum, não no comando.** `caixa_arvore` desenha o número e o destaque, `campos.rs`
   dá a ordem e `fluxo_cmd.rs` dá a linha (mostrada só na faixa da vista) e o motivo. Comando novo ganha tudo ao declarar as entradas.
2. **Uma ordem de uso só.** As caixas declaradas seguem a ordem do descritor, mesmo que o painel as desenhe em outra.
   Número, Tab, Enter e avanço sozinho leem a mesma lista. As caixas sem descritor ficam na ordem do desenho.
3. **Concluir desligado com motivo.** Falta entrada obrigatória, ou o cálculo em dia deu erro no próprio comando: o
   botão, o "Aplicar e continuar" e o ✔ perto da alça desligam, e a dica diz a caixa ou o erro. O Enter mostra o mesmo
   motivo num aviso. Se o cálculo em dia deu certo, sem aviso, nada bloqueia, mesmo que o descritor espere mais.
   Com o cálculo atrasado o Concluir continua esperando por ele, como antes (B568).
4. **Enter e Esc não mudam de dono.** Primeiro a janela de espera do Concluir, depois a pergunta de salvar, depois o
   comando. O Esc segue desfazendo um nível por vez (B468).
5. **Laranja só para aviso.** A caixa ativa de face ou aresta usa a cor de destaque do tema.
6. **Próximo passo na barra de baixo.** `proximo.rs` já sugeria os comandos seguintes; ganhou opção para desligar
   (`acabamento.proximo`) e a linha do arquivo vazio, com a aula da bancada. Nada acende na peça.
7. **Grupos na ordem do trabalho:** esboço, base, detalhe, acabamento, conferir, folha. Mudaram Sólidos e Montagem; as
   outras já seguiam. A bancada em que a pessoa tinha movido ou fechado barras guarda a ordem de antes
   (`LayoutBarras::ordem_antiga`, layout versão 4). Restaurar as barras traz a ordem nova.

## Código removido

- `ajuda_cmd::{Tela, Contexto, proximo_passo}`: a linha de status saiu no B434 e `proximo.rs` faz esse papel. Os textos
  de arquivo vazio foram para `proximo::primeiro_passo`.
- `config_camadas::reforcar`: `sincronizar` repõe os valores travados a cada quadro.
- `sketch_fluxo::repete`: ninguém lia. `todas` e `textos` servem só aos testes e ficaram neles.

## Consequências

- Membro estrutural sem linha: o Enter não o descarta mais; ele diz o que falta. Sair por outro comando ainda descarta.
- Os painéis próprios da montagem (espelhar, repetição, reuso, fileira) usam o mesmo botão com motivo, mas ainda não a
  caixa numerada, porque não passam por `campos.rs`.
- Quem só fixou grupos na faixa, sem mover barras, mantém os fixos e vê a ordem nova.
