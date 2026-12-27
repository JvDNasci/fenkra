# Sketch

[Português](sketch.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/sketch.md](../benchmark/sketch.md) (in Portuguese).

## ✅ Done

- **Line and chained profile** (Line) — Tool::Line; automatic constraints while drawing.
- **Circle and arc** (Circle, 3-point circle, 3-point arc, center arc) — Tool::Circle, Circle3, Arc3, ArcCenter.
- **Geometric constraints** (Constraints) — Kind: Coincident, Horizontal, Vertical, Parallel, Perpendicular, Equal, Tangent, Concentric, Midpoint, PointOnCurve, Fixed, Symmetric…
- **Dimensions (dimensional constraints)** (Smart dimension) — Tool::Dimension (+H, V, angle, radius, diameter); expressions with parameters and decimal comma.
- **Solver and sketch state** (Solver with state) — Test sub_restrito_e_conflito; arrastar_ponto_preso_mantem_restricoes. `BM-SKT-04`
- **Snaps and inference** (all drawing tools) — Glyph per snap type, also while dragging; inference lines H, V, ⊥, ∥ and alignment; a dimension switches between radius and diameter, and angle and supplement, by position (`sketch_snap.rs`, `sketch_cota.rs`). "Snap becomes constraint" and "Join points on release" options, on by default; Ctrl while dragging ignores snaps, and a join that would create a conflict is undone.
- **Command panel** (all tools) — Step status, mode, parameters and advanced; Rectangle, Circle, Arc and Corner are commands with a mode, the M key cycles through, and the fields are those of the viewport (`sketch_painel.rs`).
- **Direct drag** (Select) — Arc and spline by the body, keeping constraints; degree-of-freedom arrows from the Jacobian null space; value handle on fillet, offset and chain offset, which takes the whole chain (`sketch_arraste.rs`).
- **Constraint bar** (Select) — Opens on selection and stays open; solved ghost, red if it conflicts, with a time budget (`sketch_barra.rs`).
- **Shaded profile and what to show** (panel, Show) — Closed outline shaded by `loops`; checkboxes for profile, points, dimensions, constraints, construction and projected; slicing bodies on the plane on screen only (`sketch_sombra.rs`). Clicking the shade selects the region's curves with inner loops; Shift adds, Ctrl removes. The shade does not enter analysis modes.
- **Curve offset** (Offset) — Tool::Offset. The sketch axis and zero distance are refused with a message.
- **Mirror and symmetry** (Mirror) — Tool::Mirror. A point on the line is shared by both halves, what is already symmetric is not repeated, the circle radius follows the original and the spline handle goes along (`sketch_espelho.rs`).
- **Clicks that attach** (all shapes) — Any click of any shape keeps what the snap glyph showed; an impossible shape states why and leaves no loose point (`sketch_prende.rs`).
- **Check outlines** — Open ends, meetings of three or more curves and overlapping points, counted as the profile closes (`sketch_sobre.rs`).
- **Sketch fillet and chamfer** (Fillet, chamfer) — Tool::Fillet, Chamfer. Consecutive corners with the same value are made equal to the first, with a single dimension; chamfer with equal distances, two distances or distance and angle; works between lines and between line and arc (`sketch_canto_arco.rs`); keeping the corner leaves a point with the dimensions of the old corner, and this happens by itself when a length dimension, a fixed point or another curve depends on the corner (`sketch_canto.rs`). `BM-SKT-06`
- **Project / convert 3D edges** (Convert) — The whole face comes in one click, with one link per edge (`sketch_face.rs`); each link toggles between profile and construction in the panel. Tool::Convert recognizes line, arc, circle and ellipse exactly from the edge formula (`projecao.rs`, ADR 0024); associative, isolated or instant policy and link state in the panel. If the source changes type or number of points, the link rebuilds the shape by itself (`vinculo.rs`).
- **Sketch pattern** (Linear pattern, Circular pattern) — Tool::PatLinear and PatCircular; quantity by expression in a label over the drawing, rows, total angle and skipped instance; copies follow the original with no degrees of freedom (`sketch_padrao.rs`, ADR 0124). `BM-SKT-06`
- **Rotate and scale** (Rotate, Scale) — Tool::Rotate and Scale, by click or typed value; the dimensions of the selection scale and constraints that no longer hold are removed with a warning (`sketch_transforma.rs`). `BM-SKT-05`
- **Reference image** (panel, Reference image) — PNG or JPEG behind the curves, with transparency, lock and scale from a known measurement; the file is checked before opening and goes inside the project (`sketch_imagem_ui.rs`, ADR 0154).
- **Explained conflict** (card over the drawing) — The dimension or constraint that does not fit shows which ones are redundant and offers to remove, make reference or undo (`sketch_conflito.rs`).
- **Subtree and domains** (tree) — Geometries, Constraints and Domains with names; a domain is a command's profile or guide in place of the whole sketch (`sketch_dominio.rs`, ADR 0124). Fillet, chamfer and split keep the domain closed; curves and constraints can also be deleted from the tree.

## 🟡 Partial

- **Rectangle and variants** (Rectangle, center rectangle) — Tool::Rect, RectCenter; no 3-point (tilted) or parallelogram. `BM-SKT-01`
- **Spline** (Spline (Bézier handles)) — Tool::Spline with handles and inflections (alpha.25). Does not find tangency with other sketch elements (DR-02); no control polygon mode in the sketch. `DR-02`
- **Polygon and slot** (Polygon, slot) — Tool::Polygon with 3 to 40 sides, inscribed or circumscribed, and straight Slot with total width on the perpendicular. No arc slot in the sketch (SmArcSlot exists only in sheet metal). `BM-SKT-03`
- **Trim** (Trim) — Tool::Trim on line, arc, circle, ellipse and spline (`sketch_relimita.rs`), with a dashed red segment and cuts marked before the click; Shift switches to Extend. A line cut in the middle becomes two on the same straight line, and the spline is measured along the drawn curve. `DR-50`
- **Extend / trim-extend** (Extend) — Tool::Extend on line, arc, elliptical arc and spline, with a preview up to the target; the spline follows the end tangent. Shift switches to Trim. `DR-51`
- **Split** (Split) — Tool::Split on line, arc, circle, ellipse and spline (`sketch_divide.rs` in the core and in the app), with the cut at a stuck point, intersection, midpoint or free; circle and full ellipse need two clicks, and the spline is split only at an interior point. The length dimension becomes a distance between the ends; equality and midpoint of the whole line are removed with a warning. `DR-51`
- **Vary by configuration** (dimension field) — The dimension starts following a parameter, with a column in the design table and the value in the chosen configuration (`config_cota.rs`, `cota_config.rs`). `B102`
- **Move and copy** (Move, copy) — Tool::Move and Copy, which repeats until Esc and takes internal constraints; no dedicated stretch. `BM-SKT-05`
- **Intersection with 3D** (Intersection) — Tool::Intersect finds all points, exact by formula or by the kernel; the number of points is fixed on creation. `DR-06`
- **Window and crossing selection** (Select) — Drag on empty space: to the right takes what is inside, to the left also what it touches. Double-click takes the connected chain, used by Offset, Fillet and Chamfer (`sketch_cadeia.rs`). `DR-05`
- **External geometry in the sketch** (Convert) — Convert creates a link with a policy per sketch and per link; the sketch has its own origin and orientation. No published-only filter. `DR-18`
- **3D sketch** (3D wireframe) — No constrained 3D sketch; there are 3D polyline/spline/helix in the wireframe (RefKind). `BM-SKT-08`

## ❌ Not there yet

- **Elliptical arc and conic in the sketch** (—) — The ellipse has a tool (Tool::Ellipse, dimensioned axes) and its arc comes from Trim; drawing the arc directly and the conic do not. A conic exists in the 3D wireframe (RefKind::Conic). `BM-SKT-02`
- **Close arc and complement** (—) —  `DR-52`
- **Text in the sketch** (—) —  `BM-SKT-07`
