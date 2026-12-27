# Fenkra documentation

[Português](README.md) · **English**

User and contributor guides are available in Portuguese and English. The internal project records are
kept in Portuguese only: `arquitetura/` (ADRs, maps, provenance), `requisitos/`, `specs/`, `benchmark/`,
`backlog/`, `contextos/`, `pesquisa/`, `validacao/`, `video/` and most of `biblioteca/`.

## Where to start

| I want to… | Read |
|---|---|
| use the program | [How to use Fenkra](produto/como-usar-o-fenkra.en.md) |
| understand the product | [Vision](produto/visao.en.md) → [Roadmap](produto/roadmap.en.md) → [Glossary](produto/glossario.en.md) |
| build, test, make a release | [Development](desenvolvimento.en.md) |
| know what already works | [Checklist](requisitos/checklist.md) (in Portuguese) and [Modules](modulos/README.en.md) |
| know what comes next | [Backlog](backlog/backlog.md) (in Portuguese) |
| compare with other CADs | [Benchmark](benchmark/README.md) (in Portuguese): feature and workflow catalog |
| understand a technical decision | [ADRs](arquitetura/adr/) (in Portuguese) |

## Layout

```
docs/
  README.md            this index
  desenvolvimento.md   build, test, FENKRA_DEMO_* variables, release, git
  produto/             vision, roadmap (with current status), glossary
  arquitetura/         ADRs, open source reuse, provenance record
  requisitos/          requirements by area (RF-/RNF- IDs) and the feature checklist
  specs/               feature sheets (template + creation modes)
  modulos/             one file per module: what exists, workflow, gaps
  benchmark/           feature and workflow comparison catalog (public sources only)
  backlog/             backlog.md (open) and historico/ (backlogs of alphas 1–26)
  contextos/           user reference material and the design review (DR-01…DR-58)
```

## Conventions

- **Backlog IDs:**
  - `DR-NN`: slide of the [design review](contextos/design-review.md) (in Portuguese);
  - `CTX-<topic>`: a [context](contextos/README.md) (in Portuguese) text;
  - `BM-<module>-NN`: gap found in the [benchmark](benchmark/README.md) (in Portuguese).
- **Requirements:** `RF-<area>-NNN` / `RNF-NNN` (see [requirements](requisitos/README.md) (in Portuguese)).
- **External sources:** public documentation only, rewritten in our own words, with every URL recorded in
  [provenance](arquitetura/procedencia.md) (in Portuguese) and in [benchmark/fontes.md](benchmark/fontes.md) (in Portuguese).

## Trademark notice

Fenkra is not affiliated with, sponsored or endorsed by any CAD software vendor. Third-party product names
belong to their owners and do not appear in the software, the code or the documentation, not even as
compatibility claims; only trusted free software is named. The sources consulted are listed only in
[provenance](arquitetura/procedencia.md) (in Portuguese) and in [benchmark/fontes.md](benchmark/fontes.md) (in Portuguese). The program's
Help → About screen repeats this notice.
