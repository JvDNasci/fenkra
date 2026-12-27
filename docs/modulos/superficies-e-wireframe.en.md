# Surfaces and wireframe

[Português](superficies-e-wireframe.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/superficies-e-wireframe.md](../benchmark/superficies-e-wireframe.md) (in Portuguese).

## ✅ Done

- **Reference points** (Point) — PointCoords, PointOnCurve, PointOnSurface, PointBetween, PointCenter, PointTangent… `DR-49`
- **Reference lines** (Line) — LinePoints, LineDir, LineAngle, LineNormalSurface, LineBisector, LinePlanes, LineAxis.
- **Projection** (Projection) — CurveProject, CurveProjectSurf, PointProject.
- **Intersection** (Intersection) — CurveIntersect.
- **Connection and corner curves** (Connect, corner) — Connect, Corner; test conector_g3_e_canto_entre_linha_e_spline.
- **3D spline, helix, spiral** (Spline, helix, spiral) — Spline, SplineControl, Helix, Spiral.
- **Swept surface** (Surface sweep) — SurfSweep, SurfSweepX (advanced).
- **Blend** (Blend) — SurfBlend.
- **Surface offset** (Offset) — SurfOffset; test superficies_varredura_avancada_offset_filete…
- **Split and trim** (Split, trim) — SurfSplit, SurfTrim.
- **Extend / extrapolate** (Extrapolate) — SurfExtrapolate.
- **Close surface / sew to body** (Close surface, sew) — CloseSurface, SewSurface.
- **Healing** (Heal) — SurfHeal.

## 🟡 Partial

- **Reference planes** (Plane) — Many modes; a face plane stays alive when the face disappears (DR-21); plane on curve without a mode by projected point (DR-04). `DR-21`
- **Extract / multiple extract** (Extract) — SurfExtract/SurfMulti; propagation exists only in the interface (extract.rs) and is not redone on recompute; missing from the menu of other commands (DR-13, DR-14). `DR-14`
- **Extruded and revolved surface** (Surface extrude / revolve) — SurfExtrude with lengths only: "up to element" is missing (DR-24). `DR-24`
- **Surface from sections (loft)** (Surface loft) — SurfLoft with one guide. `BM-SUP-01`
- **Fill** (Fill / Fill boundaries) — SurfFill and BoundaryFill do not accept sketch lines or chain selection (DR-13). `DR-13`
- **Join (knit/stitch)** (Join) — CurveJoin and SurfJoin exist; did not join 4 sketch lines (DR-13). `DR-13`
- **Ruled surface** (Connect surfaces) — SurfConnect covers part of it. `BM-SUP-02`
- **Surface fillet** (Surface fillet) — SurfFillet, SurfEdgeFillet; rendering breaks on surface fillets (DR-10). `DR-10`
- **Analyses (zebra, curvature, deviation)** (Zebra, curvature) — Zebra exists; deviation and continuity check are partial. `BM-SUP-03`
- **Elements of each command** (Tabbed panel) — Panels with tabs and icons (alpha.25); order and "up to element" not yet uniform (DR-25..29). `DR-25`
