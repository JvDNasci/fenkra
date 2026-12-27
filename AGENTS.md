# AGENTS.md

**English** · [Português](AGENTS.pt-BR.md)

Instructions for AI coding assistants working on Fenkra, an open source parametric 3D CAD (Rust, egui, wgpu,
OpenCASCADE through `cxx`). Code, identifiers, comments and messages are in Portuguese; keep it that way.

## Crate map

| Crate | Role |
|---|---|
| `fenkra-core` | Document, feature tree (`FeatureKind` in `src/doc.rs`), parameters, sketch and solver |
| `fenkra-kernel` | C++ facade over OpenCASCADE (`cpp/*.inc`) |
| `fenkra-malha` | Mesh bodies: formats, repair, decimation, booleans |
| `fenkra-solidos` | Recompute: solids, surfaces, sheet metal, frames, library (`src/lib.rs` is large: search first) |
| `fenkra-montagem` | Assembly constraints, joints, mechanisms, BOM |
| `fenkra-desenho` | Drawing sheets, views, dimensions, export |
| `fenkra-project` | Versions, revisions, part numbers |
| `fenkra-app` | egui interface and viewport (`src/app.rs` is large; most commands have their own `*_ui.rs`) |
| `fenkra-cli`, `fenkra-mcp` | Automation without the interface |

Other crates (formats, CAM, simulation, flow, laminates, costs, tolerances, render, server) are in `crates/`.
To find a command: `git grep -n "name of the command" crates` (names are in Portuguese; the English labels are in the
`textos_*.rs` and `i18n.rs` files of `fenkra-app`).

## Commands

```bash
cargo run -p fenkra-app --release
cargo test --workspace
cargo test -p fenkra-solidos aba_
cargo run -p fenkra-cli -- ajuda
```

Setup (Windows x64, MSVC, OpenCASCADE via vcpkg, `OCCT_ROOT`): [docs/desenvolvimento.en.md](docs/desenvolvimento.en.md).
Without OpenCASCADE the workspace still builds and runs the tests that do not need solids.

## Reproduce a failure without the interface

Make a minimal part from scratch. Do not ask the user for their files.

```bash
cargo run -p fenkra-cli -- recalcular part.fkx
cargo run -p fenkra-cli -- roteiro script.json --saida part.fkx
cargo run -p fenkra-mcp -- --configuracao --pasta path/to/folder
```

The first prints the status of each feature; the second builds a part from JSON commands
([format](docs/formatos/api-json.en.md)); the third prints the MCP server configuration for an AI client
([guide](docs/automacao/mcp.en.md)). Ready examples: `exemplos/cli/`.

## Prove a fix with a test

1. Write a `#[test]` in the crate that owns the bug. Build the document in code, recompute it
   (`fenkra_solidos::recompute`) and check status, volume and bounding box. Example: `tests_aba_curva` in
   `crates/fenkra-solidos/src/lib.rs`.
2. Run it and see it fail for the reason in the report.
3. Fix the cause, not the symptom. Run the test again, then `cargo test --workspace`.

## Project rules

- Work on `develop`. One commit per backlog item, in Portuguese, quoting its ID. Commit only when the person asks.
- New interface text needs its English translation (`i18n.rs` or a `textos_*.rs` table).
- New command or workbench follows [the interface standard](docs/benchmark/detalhe/interface.md): colors from the
  theme only.
- New `.rs`, `.cpp`, `.h` or `.inc` files start with `// SPDX-License-Identifier: LGPL-2.1-or-later`
  (`python scripts/spdx.py`).
- Do not edit `docs/backlog/` by hand: edit `scripts/benchmark/backlog.py` and run
  `python -I scripts/benchmark/backlog.py`.
- Architecture decisions go to `docs/arquitetura/adr/`; every source consulted goes to
  `docs/arquitetura/procedencia.md`.

## Limits

- No proprietary software or brand names anywhere. Write "advanced CAD software".
- No GPL, AGPL or unlicensed code, and no text, images or icons copied from other products. The project is
  LGPL-2.1-or-later.
- Never put user names, personal paths, project names or client geometry in code, tests, issues or pull requests.
- Before the first pull request the person (not the assistant) accepts the [CLA](CLA.md) with the sentence it gives,
  and the pull request says that AI was used. See [CONTRIBUTING.en.md](CONTRIBUTING.en.md).
- Never open issues or pull requests without the person reviewing and asking for it.
