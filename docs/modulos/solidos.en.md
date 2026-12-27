# Solids

[Português](solidos.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/solidos.md](../benchmark/solidos.md) (in Portuguese).

## ✅ Done

- **Extrude (add)** (Extrude) — FeatureKind::Extrude with Extent (incl. UpToSurface), taper, thin, dir; ExtrudeDraftFillet.
- **Extruded cut** (Pocket) — Cut, CutBlind, CutUpTo.
- **Revolve** (Revolve / Groove) — Revolve, Groove; test revolucao_com_comando_de_angulo.
- **Sweep** (Sweep) — FeatureKind::Sweep.
- **Edge fillet** (Fillet) — Fillet, FilletAll, FilletFull, FilletFaceFace.
- **Chamfer** (Chamfer) — Chamfer, ChamferAll, ChamferDistAngle, ChamferTwoDist.
- **Draft angle** (Draft) — FeatureKind::Draft.
- **Patterns and mirror** (Linear/circular/point pattern, mirror) — Pattern, Mirror; PatternPoints.
- **Booleans between bodies** (Combine) — Combine(Add/Cut/Intersect).
- **Split body** (Split body) — SplitBody.
- **Primitives** (Primitives) — Prim(Box, Cylinder, Cone, Wedge, Sphere, Prism, Torus).
- **Move / copy body** (Move body) — MoveBody (Translate, Rotate, Symmetry, Affinity).
- **Scale** (Scale) — FeatureKind::Scale.

## 🟡 Partial

- **Loft (multi-section)** (Loft) — Loft has sections, ruled, closed, op; start/end constraint, tension, guides and interactive collector are missing (DR-07). `DR-07`
- **Hole** (Hole) — HoleKind: Simple, Counterbore, Countersink, Spotface; countersink is born with a fixed 90°; shell fails with a countersunk hole (DR-02). `B48`
- **Thread** (Thread) — Thread with modeled and end; no custom pitch/profile, start offset or chamfer; tap has bugs; no preview (DR-02, DR-03). `DR-03`
- **Variable fillet** (Variable fillet) — FilletVar exists; no editable intermediate control points. `B49`
- **Shell** (Shell) — Shell with a single thickness only; fails with spline and countersunk hole; outward produces a radius with no sharp option (DR-02, DR-07). `DR-07`
- **Stiffener rib** (Rib) — Stiffener: thickness, depth, reverse, to_body; no side/both sides (DR-05). `DR-05`
- **Thicken / thickness** (Thickness / Thicken surface) — Thickness and ThickSurface; failed on a solid face (DR-12). `DR-12`
- **Helix / spring (coil)** (Helix (wireframe) + sweep) — Helix in the wireframe (RefKind::Helix) + Sweep; no direct spring command. `BM-SOL-02`
- **Persistent references** (Clicked point + face_owner) — Points matched by proximity; the fillet is lost when the profile changes (DR-11). See ADR 0010. `DR-11`

## ❌ Not there yet

- **Emboss and engrave** (—) —  `BM-SOL-01`
- **Direct modeling** (—) —  `BM-SOL-03`
