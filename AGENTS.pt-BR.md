# AGENTS.md

[English](AGENTS.md) · **Português**

Instruções para assistentes de IA que mexem no Fenkra, um CAD 3D paramétrico open source (Rust, egui, wgpu,
OpenCASCADE via `cxx`). Código, nomes, comentários e mensagens são em português.

## Mapa dos crates

| Crate | Papel |
|---|---|
| `fenkra-core` | Documento, árvore (`FeatureKind` em `src/doc.rs`), parâmetros, sketch e solver |
| `fenkra-kernel` | Fachada C++ do OpenCASCADE (`cpp/*.inc`) |
| `fenkra-malha` | Corpos de malha: formatos, reparo, decimação, booleanas |
| `fenkra-solidos` | Recálculo: sólidos, superfícies, chapa, estrutural, biblioteca (`src/lib.rs` é grande: busque antes) |
| `fenkra-montagem` | Restrições, juntas, mecanismos, BOM |
| `fenkra-desenho` | Folhas, vistas, cotas, exportação |
| `fenkra-project` | Versões, revisões, PN |
| `fenkra-app` | Interface egui e viewport (`src/app.rs` é grande; a maioria dos comandos tem o seu `*_ui.rs`) |
| `fenkra-cli`, `fenkra-mcp` | Automação sem interface |

Os outros crates (formatos, usinagem, simulação, escoamento, compósitos, custos, tolerâncias, render, servidor)
estão em `crates/`. Para achar um comando: `git grep -n "nome do comando" crates`.

## Comandos

```bash
cargo run -p fenkra-app --release
cargo test --workspace
cargo test -p fenkra-solidos aba_
cargo run -p fenkra-cli -- ajuda
```

Preparar o ambiente (Windows x64, MSVC, OpenCASCADE pelo vcpkg, `OCCT_ROOT`):
[docs/desenvolvimento.md](docs/desenvolvimento.md). Sem o OpenCASCADE o projeto ainda compila e roda os testes
que não precisam de sólidos.

## Reproduzir uma falha sem a interface

Faça uma peça mínima do zero. Não peça os arquivos da pessoa.

```bash
cargo run -p fenkra-cli -- recalcular peca.fkx
cargo run -p fenkra-cli -- roteiro roteiro.json --saida peca.fkx
cargo run -p fenkra-mcp -- --configuracao --pasta caminho/da/pasta
```

O primeiro mostra o status de cada item; o segundo monta a peça a partir de comandos em JSON
([formato](docs/formatos/api-json.md)); o terceiro imprime a configuração do servidor MCP para o cliente de IA
([guia](docs/automacao/mcp.md)). Exemplos prontos: `exemplos/cli/`.

## Provar a correção com um teste

1. Escreva um `#[test]` no crate dono da falha. Monte o documento em código, recalcule
   (`fenkra_solidos::recompute`) e confira status, volume e caixa envolvente. Exemplo: `tests_aba_curva` em
   `crates/fenkra-solidos/src/lib.rs`.
2. Rode e veja falhar pelo motivo do relato.
3. Corrija a causa, não o sintoma. Rode o teste de novo e depois `cargo test --workspace`.

## Regras do projeto

- Trabalhe na `develop`. Um commit por item de backlog, em português, citando o ID. Commit só quando pedirem.
- Texto novo de interface tem tradução em inglês (`i18n.rs` ou uma tabela `textos_*.rs`).
- Comando ou bancada nova segue [o padrão de interface](docs/benchmark/detalhe/interface.md): cores só do tema.
- Arquivo `.rs`, `.cpp`, `.h` ou `.inc` novo começa com `// SPDX-License-Identifier: LGPL-2.1-or-later`
  (`python scripts/spdx.py`).
- Não edite `docs/backlog/` à mão: edite `scripts/benchmark/backlog.py` e rode
  `python -I scripts/benchmark/backlog.py`.
- Decisão de arquitetura vira ADR em `docs/arquitetura/adr/`; toda fonte consultada entra em
  `docs/arquitetura/procedencia.md`.

## Limites

- Nada de nomes de software ou marcas proprietárias. Escreva "softwares de modelagem CAD avançados".
- Nada de código GPL, AGPL ou sem licença, nem texto, imagem ou ícone copiado de outro produto. O projeto é
  LGPL-2.1-or-later.
- Nunca ponha nome de usuário, caminho pessoal, nome de projeto ou geometria de cliente em código, teste, issue
  ou pull request.
- Antes do primeiro pull request a pessoa (não o assistente) aceita o [CLA](CLA.md) com a frase dele, e o pull
  request diz que houve uso de IA. Veja [CONTRIBUTING.md](CONTRIBUTING.md).
- Não abra issue nem pull request sem a pessoa revisar e pedir.
