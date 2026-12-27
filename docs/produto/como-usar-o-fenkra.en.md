# How to use Fenkra

[Português](como-usar-o-fenkra.md) · **English**

A guide for people modeling in Fenkra. It explains the gestures that work across the whole program and, per
workbench, what each command does and when to use it. Fenkra is in alpha: where a command still has a known
defect, the text says **being fixed**, with no date. The status was taken on 2026-11-21 (develop after
alpha.41).

The goal is for every command to work the same way (the contract in
[ADR 0107](../arquitetura/adr/0107-contrato-de-feature.md) (in Portuguese)). While the migration is not finished, some
commands still use the old way; the guide says where.

Terms: see the [glossary](glossario.en.md).

---

## 1. Navigating the 3D view

| Gesture | What it does |
|---|---|
| **Middle button + drag** | Rotates the view. Orbit is free, 360° in any direction: it goes over and under the part (Alt+L switches to turntable rotation, which stops at 90°) |
| **Shift + middle button + drag** | Pans the view |
| **Mouse wheel** | Zooms toward the point under the cursor |
| **Right button** | Only opens the context menu. It does not rotate or pan |
| **Alt+C** (or double-click the middle button on the model) | Sets the orbit center at the point under the cursor |
| **N** | Aligns the view to face the face under the cursor (normal to face) |
| **F** | Fits everything |
| **Alt+Z** and drag | Window zoom |
| **Alt+←** and **Alt+→** | Previous and next view, without touching the model's undo |
| **Alt+I** | Copies the view image |
| **O** | Switches between perspective and orthographic |
| **Ctrl+1 to Ctrl+7** | Standard views (front, back, right, left, top, bottom, isometric) |
| **H** / **Shift+H** | Hides the selection / shows what was hidden |
| **View cube** (top right corner) | Click a face, edge or corner of the cube to go to that view |

Shortcuts depend on the navigation style chosen in the preferences; the table shows the default.

---

## 2. Selection

### 2.1 In the view and in the tree

- **Click** selects the face, edge, vertex, plane or curve under the cursor. A plain click never deselects
  what was already selected.
- **Ctrl + click** adds or removes an item from the set. **Click on empty space** clears the selection.
- **Alt + wheel** over the model cycles through elements stacked under the cursor ("select other").
- **Dragging left to right** does a window selection (takes what is entirely inside); **right to left**
  does a crossing selection (takes what it touches).
- The **tree** and the 3D view share the same selection: clicking a tree item highlights it in 3D and vice
  versa.
- **Esc** undoes one level at a time: closes the open list, then clears the selection, then leaves the
  command.

### 2.2 Command selection box

Inside a command, each input (profile, edges, faces, surface...) is a **selection box**. The active box is
highlighted and receives the next click, in 3D or in the tree.

- **Tab** and **Shift+Tab** move to the next box or back; **Enter** advances while there is a box ahead and,
  on the last one, finishes.
- In a list-style box: click marks the item, **Ctrl** adds, **Shift** marks a range, **Del** or **X**
  removes the marked ones. Clicking again in 3D on an already chosen item removes it.
- During a command, the selection filter accepts only the type the active box asks for (e.g. only edges).
- The command shows **TO PICK** while a required input is missing; it is not an error, the
  preview is just waiting.

**Being fixed:** the tree-style box, with the same gestures in every field, exists today in only a few fields
(fill, join, surface loft, fillet and chamfer, flanges). In several commands the input is still an old list
without Tab (shell, draft angle, thickness, direct edit), a sketch menu (profile commands), a plane menu, or
a text with a coordinate and the "use the selected face" button (thread, joggle, bend, louver, plate,
gusset). The migration is in the ADR 0107 waves.

### 2.3 Chain and join

- **Tangent chain**: in a curve or edge box, the "follow tangents" option makes one click take the whole
  tangent sequence. Today it works on the curved flange, in the "extract with tangency" menu and, on open,
  in Fill, Join and curve Join.
- **Join on the fly**: the goal is that curves of different origins (two sketches, a body edge and an
  extracted curve) go into the same field together and the command joins them by itself, with "join" on the
  item's right button. **Being fixed**: today each profile command accepts only one whole sketch; to join
  curves of different origins, first create a **curve Join** (Surfaces).
- **Extract** is still Extract: the extracted face, edge or border stays in the tree as an Extract feature,
  linked to the part. Use Extract when you want to reuse part geometry as input for another command.
  **Being fixed**: an extracted edge still loses its exact type (it becomes an approximate curve).

---

## 3. Command flow

Every command follows the same top-to-bottom order in the panel:

1. **Support**: what receives the operation (profile, edges, faces, surface). Pick it in 3D or in the tree.
2. **Mode**: the variant (e.g. edge, profile or surface flange; constant or variable fillet).
3. **Parameters**: values, direction (**⇄ reverse direction** button or the clickable arrow in 3D), limits
   and material position.
4. **Advanced**: rare options, collapsed.

During the command:

- **Preview**: the result appears translucent as soon as the support is valid and changes with each field.
  In heavy commands the preview is light (lines or boxes) and the full result comes on finishing.
- **3D handles**: arrows, arcs and diamonds drag values (length, angle, radius, count). Click the value
  label to type it; fields accept expressions with parameters.
- **Error**: shows at the top of the panel and next to the preview, with the cause. Fix the field and the
  preview comes back.
- **Finish** (Enter), **Ctrl+Enter** (apply and stay in the same command), **Cancel** (Esc).

**Being fixed:**
- Today Finish does not block on error: the command enters the tree with ✖ and the repair assistant opens.
  The goal is to validate before OK, wait for the computation with the screen frozen and not close the panel
  on failure.
- If the computation is still running, Finish may close before the result returns.
- The reverse button still has different names in some commands (boxes "reverse sense", "outward", "mirror
  section") and is missing in others (revolve, sweep, loft, pattern, surface extrude and revolve).

---

## 4. Single click and double click on the icon

- **Single click** on the icon runs the command **once** and returns to selection when it finishes.
- **Double click** **pins** the command: the icon is highlighted and the command reopens by itself after each
  completion. Release it with **Esc**, another click on the icon or by opening another command.
- In the sketch this applies to line, rectangle, circle, arc, point, dimension and constraint.
- **Double-clicking a face** of the part opens the command that created it.

---

## 5. Tree

- The tree is on the left. With a command open, the command panel takes the column and the tree collapses
  into an arrow; with the panel undocked (floating), the tree is transparent over the view.
- Tree order is the **timeline**: commands are computed top to bottom. The **rollback marker** disables what
  comes after it.
- **A feature is shown inside what generates it**: a sketch consumed by an extrusion appears inside it; what
  a command generates hangs from it. This is presentation only: computation order does not change.
- **Dragging** an item changes its position in the timeline (when dependencies allow) or moves it into a
  folder. Folders do not change computation order.
- Marks: ✖ error, ⚠ warning, ⟳ out of date. Right-click to edit, suppress, rename, delete or "Update this
  feature".
- The **repair assistant** opens by itself when a command loses its reference and closes when nothing is
  broken anymore; it shows candidates in 3D to replace the lost input.

---

## 6. Workbenches and commands

Legend: **ok** = works in common use; **being fixed** = has a known defect in the backlog.

### 6.1 Sketch

| Command | When to use | Status |
|---|---|---|
| Line, rectangles (2 points, center, 3 points, parallelogram), circles (center, 3 points, tangent to 3), arcs (3 points, center), slot, polygon, point | Draw the flat profile of a command | ok. **Being fixed**: an unattached line ends at the first segment (the goal is to keep chaining until Esc) |
| Spline | Free curves (wing profile, organic outlines) | **being fixed**: the spline has three internal definitions and reaches some commands faceted (B559) |
| Dimensions (distance, horizontal, vertical, angle, radius, diameter) and constraints (coincident, horizontal, vertical, parallel, perpendicular, tangent, equal, concentric, midpoint, fixed, symmetric) | Lock shape and size | ok; collinear, spline continuity and arc dimension are missing |
| Move, copy, mirror, offset, fillet, chamfer, trim (click or brush), extend, convert, intersect | Edit the sketch | ok |

Type the value next to the cursor to dimension while drawing; H and V force horizontal and vertical; Ctrl
turns snapping off.

### 6.2 Solids

| Command | When to use | Status |
|---|---|---|
| Extrude (add, remove, intersect) | Give thickness to a profile in one direction, with eight end conditions (blind, mid-plane, two directions, through all, up to next, up to last, up to plane, up to surface) | ok; profile from one sketch only |
| Revolve | Turned parts around an axis | ok; no reverse and no "up to" ending (being fixed) |
| Hole | Simple, counterbore, countersink or spotface hole, with cosmetic or modeled thread, by standard | ok |
| Sweep | Profile following a guide (rib, tube, groove) | ok; no reverse |
| Multi-section (loft) | Transition between two or more profiles | ok; no guides |
| Rib | Thin wall from sketch lines | ok |
| Primitive | Box, cylinder, sphere and the like on a plane | ok |
| Plastic features (boss, snap fit, grille, lip) | Injection-molded parts | ok |
| Fillet and chamfer | Round or bevel edges; variable, face-to-face and full fillet | ok |
| Shell | Hollow out the solid, opening faces | ok; old face list (being fixed) |
| Draft angle, thickness, direct edit | Change faces of a finished part | ok; old face list (being fixed) |
| Thread | Thread on a cylindrical face, by standard | ok; face chosen with a button (being fixed) |
| Pattern, mirror, scale, move body | Repeat, mirror, scale or position | ok; pattern and mirror have no reverse |
| Combine | Boolean between bodies of different collectors | ok |
| Thicken, close, sew, split body, fill from boundaries | Go from surface to solid | ok; the side is only reversed by the 3D arrow (being fixed) |
| Freeform | Model with a subdivision cage and convert to B-rep | ok |
| Mesh | Import, repair, decimate, mesh boolean, convert | ok |

### 6.3 Surfaces and wireframe

| Command | When to use | Status |
|---|---|---|
| Reference planes, points, lines and curves | Build the skeleton of a shape | ok; curves become an internal approximation (being fixed, B559) |
| Extract face, several faces, outline, edge | Reuse part geometry as input | ok; an extracted edge loses its exact type (being fixed) |
| Surface extrude and revolve | Surface from a curve | **being fixed**: no reverse, no symmetric, a single curve (B561, B562), faceted spline surface (B559) |
| Sweep, advanced sweep, multi-section, ruled | Surfaces guided by curves | ok; single-curve input |
| Fill, blend, connect | Close holes and join with G0/G1/G2 continuity | ok; continuity measured on samples (being fixed) |
| Offset | Surface parallel to another | ok, the most complete in validation |
| Join, curve join, heal, untrim, part | Sew and repair surfaces | ok |
| Split, trim, regions, extrapolate | Cut, keep one side, extend | ok; reverse only by the arrow (being fixed) |
| Surface fillet and edge fillet | Round between surfaces | ok; the panel does not show reverse yet |
| Transform, analyses | Move/rotate/mirror elements; check connection and deviation | ok |

### 6.4 Sheet metal

Thickness, radius, K-factor, material and style are in **Sheet metal › Sheet parameters**, not in each
command.

| Command | When to use | Status |
|---|---|---|
| Base wall (from sketch or surface) | First plate of the part | **being fixed**: a closed spline profile comes out deformed (B558, B559) |
| Edge flange, curved flange, flange loop | Bend flanges on straight edges, curved edges or around a face outline | ok; **being fixed**: the three modes become a single "Edges" mode (B560) |
| Profile flange | Flange following a drawn open profile | ok |
| Surface flange | Flange that rests on a surface (wing rib), with side 1, side 2 and end edge limits | **being fixed**: material position, reverse in all combinations and fast preview are missing; does not flatten yet (B563, B564, B566) |
| Hem | Fold the edge onto itself | ok |
| Joggle (Z offset), sketched bend, conical bend, louver | Local bends and forming | ok |
| Stamp, flanged hole, pocket | Form, punch and cut the sheet | ok |
| Flange between profiles | Transition between two closed profiles | ok; approximate flat pattern |
| Corner relief, corner closure and corner slit | Treat corners between flanges | ok |
| Convert to sheet metal | Turn a uniform-wall solid into sheet metal | ok |
| Unfold and refold (global or partial), flat pattern, DXF | View and export the flat sheet | ok; **being fixed**: switching folded/flat recomputes everything (B566) |

### 6.5 Structural and welds

| Command | When to use | Status |
|---|---|---|
| Member | Catalog profile swept along guide lines | ok on straight lines; **being fixed**: path with bend, spline and several guides as one member (B575); guide from Extract (B576) |
| Corners between members | Miter, trim, fit, tube bend | ok; **being fixed**: tube fit with cut normal to the wall and multi-tube nodes (B574) |
| End plate, gusset | Close ends and reinforce joints | ok; point chosen with a button |
| Weld | Bead between two sets of faces, cosmetic or solid | ok |
| Cut list | Bars with length, angles and export | ok; tube bend table is missing (B575) |

### 6.6 Assembly

| Command | When to use | Status |
|---|---|---|
| Insert | Bring in parts and subassemblies | ok |
| Constraints and joints | Position and give motion (coincident, distance, angle, gear, revolute, prismatic...) | ok; the preview solves on a copy and only saves if there is a solution |
| Pattern | Copy components in a line, circle or by holes | ok |
| Explode and animation | Exploded views and steps | ok |
| Parts list, assembly hole, fasteners, interference, motion study | Document and check the assembly | ok |

Assembly still uses its own selection and reverse buttons; they join the common pattern in a later wave.

### 6.7 Drawing

| Command | When to use | Status |
|---|---|---|
| Views (standard, projected, isometric, flat pattern) | Create sheets from the part or assembly | ok |
| Cuts and details | Show the inside and enlarge regions | ok |
| Smart dimension | Dimension: what is under the cursor suggests the type, Tab switches | ok |
| Balloons, tables, center marks, automatic drawing | Complete the sheet | ok |

### 6.8 3D PMI

Annotations on the model itself (measurements, geometric tolerances, roughness, weld, notes). Pick the
elements in 3D; if the selection already fits, the annotation is created right away. It follows the element
when the part changes and is marked as broken if the element disappears. Exported through STEP.

---

## 7. When something goes wrong

- **✖ in the tree**: open the repair assistant; it states the cause and, if the reference was lost, shows
  candidates in 3D.
- **A command says TO PICK**: a required input is missing; the highlighted box says which.
- **Faceted result on a spline surface**: known defect (B559), being fixed.
- Report anything strange: each report becomes a backlog item.
