# Sheet metal

[Português](chapa-metalica.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/chapa-metalica.md](../benchmark/chapa-metalica.md) (in Portuguese).

## ✅ Done

- **Sheet parameters** (Sheet parameters) — SheetParams: material, gauges, method/K-factor, suggestion from table.
- **Base wall** (Base wall) — SmWall (sketch or surface, offset, mid).
- **Profile flange (contour)** (Profile flange) — SmProfileFlange.
- **Hem and teardrop** (Hem) — SmHem (types).
- **Joggle** (Joggle) — SmJoggle (angle, plane, keep_length).
- **Corner and bend reliefs** (Corner relief) — SmCornerRelief; relief_kind on the flange.
- **Stamps, louver and flanged hole** (Stamp, louver, flanged hole) — SmStamp, SmLouver, SmFlangedHole; serial lightening holes in the web, by local height (B582).
- **Flat pattern and DXF** (Fold/Unfold) — SmUnfold; bend_lines; bend table; DXF in the drawing.

## 🟡 Partial

- **Edge flange** (Flange) — SmFlange with side, miter, minimum setback; bugs in sequential bends, multiple bends and composite neighboring flanges (DR-55..57). `DR-55`
- **Chained flange (straight + curve)** (Curved flange) — SmCurveFlange (alpha.24–26); bug when generating on an edge with curve and straight (DR-54). `DR-54`
- **Surface flange (support)** (Surface flange) — SmSurfFlange with 3 modes (alpha.26); failed in user tests, including a wing rib (DR-19, DR-23). `DR-19`
- **Sketched bend** (Sketched bend) — SmBend only with straight a–b; does not generate on a spline and does not join the radii (DR-17, DR-22). `DR-22`
- **Sheet cut** (Pocket) — SmCut; flat→folded fails when it crosses the radius (DR-20). `DR-20`
- **Unified flange command** (several commands) — Today they are separate commands (DR-54). `DR-54`

## ❌ Not there yet

- **Flange between profiles (lofted)** (—) —  `BM-CHP-01`
- **Partial unfold** (—) —  `BM-CHP-02`
- **Convert solid to sheet metal** (—) —  `BM-CHP-03`
