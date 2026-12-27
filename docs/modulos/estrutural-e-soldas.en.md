# Structural and welds

[Português](estrutural-e-soldas.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/estrutural-e-soldas.md](../benchmark/estrutural-e-soldas.md) (in Portuguese).

## ✅ Done

- **Structural member** (Member) — StructMember (paths, anchor, angle, offsets).
- **Plates, gussets and end caps** (Plate, gusset) — StructPlate, StructGusset; test estrutural_quadro_cantos_placa_reforco.
- **Cut list** (Cut list by item) — structural_groups(): item by profile + length + geometry; balloons in the drawing (B26). `DR-33`
- **Equal bodies → part + instances** (Generate assembly (items)) — Equal bodies become one part with a quantity (estrutura_para_montagem, B26). `CTX-EST`

## 🟡 Partial

- **Corner and joint treatment** (Corners and joints) — CornerMode and joints; no per-profile notch. `BM-EST-01`
- **Profile library** (Profile library) — Few families (tubes, W, U, L, bars, T); EN IPE/HEA/HEB/RHS/CHS and ABNT with dimensions are missing (CTX-PRF). `CTX-PRF`
- **Weld beads** (Weld symbol) — ISO 2553 symbol in drawing/PMI; no 3D bead. `BM-EST-02`
- **Parent structure → dynamic assembly** (Generate assembly) — Generates an assembly with parts per item, but the links stay frozen: to update, generate again; no weld subassemblies. `B50`
- **Bar optimization** (Bars (calculation)) — Bar calculation in the cut list; no optimized cutting plan. `BM-EST-03`
