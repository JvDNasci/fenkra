---
name: fenkra-solidos
description: Diretrizes da bancada Sólidos do Fenkra. Use ao criar, corrigir ou pesquisar extrusão, revolução, booleanas, filete, chanfro, casca e nomeação topológica, ou ao tocar em crates/fenkra-solidos/src/lib.rs.
---

# Sólidos

Antes de criar ou mudar um comando, siga a skill `fenkra-comando` (contrato do ADR 0107).

## Domínio

crates/fenkra-solidos/src/lib.rs, profile.rs, refs.rs; crates/fenkra-kernel/cpp/features.inc; crates/fenkra-app/src/feat_ui.rs

## Antes de agir

1. Leia a seção da área em `docs/modulos/solidos.md` e, se precisar de contexto, `docs/pesquisa/solidos.md`.
2. Consulte `E:\Migrado-do-F\Obsidian Maestro\Maestro\Projetos\Fenkra\Conhecimento\Sólidos\` antes de pesquisar de novo.
3. Veja os itens abertos: `python ~/.claude/skills/maestro/scripts/maestro.py backlog list --project Fenkra`.

## Pesquisar como funciona de verdade

Quando faltar entendimento de extrusão, revolução, booleanas, filete, chanfro, casca e nomeação topológica, busque primeiro documentação oficial do OpenCASCADE, normas,
livros e artigos técnicos, e depois documentação pública de outros CADs. Guarde uma nota por assunto
na pasta de conhecimento, com: como funciona, fórmulas, casos de borda, sintomas de falha e como
depurar. Escreva com suas palavras, sem copiar texto ou imagem, e registre as fontes em
`docs/arquitetura/procedencia.md`. Pesquise só o que a tarefa pede: pesquisa tem custo.

## Diretrizes

Preencha com o que for aprendido. Cada regra leva o motivo.

## Como verificar

`cargo test -p <crate> <filtro>`, com documento montado em código conferindo status, volume e caixa
envolvente. Mudança visual: capture com as variáveis `FENKRA_DEMO*`.

## Vizinhos

Consulte sketch, kernel, chapa quando a mudança atravessar a fronteira da área.

## Armadilhas

Registre aqui erros que se repetiram.

## Ao terminar

Comando criado ou alterado gera o material simples em `Comandos/`, como manda o `CLAUDE.md`.

## Lições do kart (B353)

- Padrão de corte pode gerar sólido inválido com status ok: confira volume contra a peça-base ou rode a validade (K-10).
- Chanfro e filete por ponto em aresta circular exigem o ponto médio exato; prefira escolher por ID (K-13).
- Forma livre vira maciça: aplique Casca ou confira massa antes da montagem.
