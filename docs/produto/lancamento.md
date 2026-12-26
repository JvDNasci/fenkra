# Critério de lançamento

Decisão de 25/12/2026: fechar o essencial, deixar todas as bancadas e comandos disponíveis no programa,
testar todos e só então lançar. BIM fica fora desta versão. Meta definida em 26/12/2026: lançar em janeiro de 2027. O que libera continua sendo o critério.

## 1. Essencial fechado

- Todo item P0 do [backlog](../backlog/backlog.md) feito, ou reclassificado com o motivo escrito.
- Nenhum defeito aberto que perca dado, gere sólido inválido ou responda "ok" quando algo falhou.
- Item P1, P2 e P3 que ficar de fora não aparece no programa como se funcionasse.

## 2. Tudo disponível

Esboço, Sólidos, Superfícies, Forma livre, Chapa, Estrutural, Montagem, Desenho, Simulação, Escoamento,
Usinagem, Compósitos, Render, gestão de versões, linha de comando e MCP. Cada bancada com ícone, dica, animação e
o limite dela dito na tela.

## 3. Tudo testado

Cada comando das barras (413 no [levantamento](../benchmark/detalhe/checklist_comandos.md) de 25/12) passa por:

| Teste | Como se prova |
|---|---|
| Resultado | teste automático com volume, medida ou conta à mão |
| Uso com mouse | roteiro em `scripts/teste_interface`: abrir, preencher, confirmar, cancelar, desfazer e editar |
| Erro | entrada errada dá mensagem que diz o que corrigir |
| Aparência | captura em tema claro, escuro e alto contraste, criticada por um modelo de imagem independente; nota 8 ou mais |
| Gravação | salvar, fechar e abrir dá o mesmo resultado |

Comando novo ou alterado passa pelas cinco provas antes de entrar na versão, não só na rodada final. A crítica visual
segue o ciclo fotografar, criticar, corrigir e fotografar de novo; as capturas vão sem nome de pessoa nem caminho do PC.

Comando que reprova volta para correção e é testado de novo. O estado de cada um é: passou, reprovou ou não testado;
"não testado" nunca conta como passou.

## 4. Provas de ponta a ponta

Plataforma de acesso com folhas, avião agrícola, asa completa, peças de treino, kart refeito, uma peça usinada, um
laminado e um conjunto parafusado, do 3D à folha.

## 5. Teste de quem usa

O usuário testa cada versão; o que ele achar passa na frente da fila. O lançamento só acontece com o sim dele.

## Ordem

1. alpha.45: o que está em andamento.
2. Uma versão por bloco: estrutural e chapa; esboço, sólidos e superfícies; montagem e desenho; simulação, usinagem
   e compósitos; interface.
3. Em cada bloco: fechar os P0, escrever os roteiros de mouse, rodar, corrigir, repetir.
4. Rodada final com tudo junto, provas de ponta a ponta e pacote de lançamento.
