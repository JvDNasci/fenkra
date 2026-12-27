# General

[Português](geral.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/geral.md](../benchmark/geral.md) (in Portuguese).

## 🟡 Partial

- **Hierarchical hide** (Eye per item) — FolderShown overrides the state of children; origin only through the menu (DR-15, DR-30). `DR-30`
- **Live preview** (Live recompute) — Live recompute; modeled thread without preview (DR-02). `DR-02`
- **Direction normal to plane/surface** (Direction) — Not every command accepts it (DR-09). `DR-09`
- **Folders and tree organization** (Geometry folders) — No "selected → new folder" with a choice of parent (DR-46). `DR-46`
- **Repair assistant** (Repair assistant) — Repair window for commands in error; no candidates in 3D (ADR 0010). `DR-11`
- **Edge rendering** (Sharp edges) — edge_smooth hides tangencies; odd lines in the render and on surface fillets (DR-08, DR-10). `DR-08`
- **Automation API** (Macros) — Own macros; no Python API (RNF-011). `BM-GER-01`
- **Save all and modified files** (Save per workbench) — Three Save buttons, Ctrl+S changes effect; the assembly does not save parts; no Save all or Save as. `B56`
- **Explanatory icons and tooltips** (Text tooltip (advanced after 5 s)) — No image, no flow, icons registered by hand. `B60`
- **Update diagnostics** (Repair assistant) — Edit only; no isolate, deactivate, reorder, work object or end of part. `B59`

## ❌ Not there yet

- **Graphics quality** (—) — Fixed deviation spread over 7 places, fixed 0.35 rad angle, fixed MSAA 4×. `B61`
