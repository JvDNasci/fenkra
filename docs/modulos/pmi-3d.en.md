# 3D PMI

[Português](pmi-3d.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/pmi-3d.md](../benchmark/pmi-3d.md) (in Portuguese).

## ✅ Done

- **3D dimensions and notes** (Dimension, note) — Pmi(0..10).
- **GD&T, datums and roughness** (GD&T, datum, roughness, weld) — NoteKind Gdt/Datum; ISO 2553 weld symbol.
- **Views and captures** (Captures) — Captures in the tree.

- **Semantic STEP AP242** (Export, "Semantic annotations (PMI)") — dimensions with tolerance (26 of the 31 OCCT
  types), 15 geometric tolerance types, datums with precedence, datum targets, linked to faces; the reread checks type,
  value, faces and order. Map of what does not cross over in [ADR 0068](../arquitetura/adr/0068-pmi-semantico-no-step-ap242.md) (in Portuguese).
- **Graphic STEP AP242 and saved views** (Export, "PMI in the file": none / graphic / graphic + semantic) —
  each annotation drawn as polylines (leader, dimension line with arrows, frame and text as strokes), roughness,
  weld, notes, balloons and legend as plain labels, and the PMI captures as saved views with the annotations
  of each; values in mm in any file unit. [ADR 0084](../arquitetura/adr/0084-pmi-grafico-e-vistas-no-step.md) (in Portuguese).

## 🟡 Partial

- **Highlight and smart leaders** (Arrow) — Highlight fails in the assembly; only one arrow; the arrow crosses the annotation (DR-31, DR-47, DR-48). `DR-48`

## ❌ Not there yet

- **Tolerance advisor** (—) —  `BM-PMI-01`
