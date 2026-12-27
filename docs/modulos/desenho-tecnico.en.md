# Technical drawing

[Português](desenho-tecnico.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/desenho-tecnico.md](../benchmark/desenho-tecnico.md) (in Portuguese).

## ✅ Done

- **Sheets, formats and title block** (Sheets, title block) — ISO/ANSI formats, ISO 7200/ABNT title blocks, ISO 5457 zones.
- **Title block and sheet template editor** (Title block) — B512: block assembled from boxes that split (cut tree, `modelo_folha.rs`), with fixed text, `{chave}` fields linked to the part, sheet and drawing (including custom properties), revision table, logo (image in rectangles, `logo.rs`) and projection symbol; dividers and size dragged on the sheet; sheet template (format, margins, block) stored in the drawing by `uid`, with a `.fkfolha` library, choice in New drawing and update of all sheets that use it. Test `tests/bloco_titulo.rs`.
- **Cuts and sections** (Cut) — Test vistas_corte_detalhe_cotas_tabelas_e_exportacao.
- **Associative dimensions** (Dimensions) — Dimensions with style, arrows and text position.
- **Balloons and parts list** (Balloons, BOM) — Automatic balloons linked to the BOM and to the cut list by item, including in structural views (B26). `DR-33`
- **Balloon and dimension features** (Automatic balloons, balloon properties) — B149: shape, lower text (split balloon), quantity, fixed width, leader nodes (add, remove, drag, new leader from a node); automatic ones with side, distance, step, window and Shift+click before confirming; align horizontally or vertically; Update renumbers by the list. Half dimension, arc length dimension and multi-line roughness.
- **Tables** (Tables) — TableKind (BOM, CutList, …).
- **Export** (PDF, SVG, DXF) — export.rs; export test.

## 🟡 Partial

- **Base and projected views** (Views) — First angle only; no third angle (ASME). `BM-DES-01`
- **Detail, auxiliary, broken, partial cut** (Detail, auxiliary) — Detail and auxiliary; no broken view or partial cut. `BM-DES-02`
- **Hatching** (Hatch) — Fixed 2.5 step with no pattern/angle properties (layout.rs). `BM-DES-03`
- **Properties by standard and inheritance** (Styles) — Styles per dimension/note; no complete standard→sheet→view chain (DR-35..43). `DR-35`
- **Welded structure drawing** (—) — Cut list and balloons by item (B26); a view per body/item and end detail are missing. `B50`

## ❌ Not there yet

- **View update and state** (Silent reload) — Models::refresh() reloads by file date; no visible state. `DR-34`
