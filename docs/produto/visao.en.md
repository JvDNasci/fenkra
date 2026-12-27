# Fenkra CAD — Vision Document

[Português](visao.md) · **English**

> Draft v0.2. To be reviewed and adjusted.

## 1. Problem

Commercial parametric CAD programs (advanced CAD B, advanced CAD A, advanced CAD D) are expensive, closed
and increasingly dependent on subscriptions and the cloud. The main open alternative, FreeCAD, works, but:

- it is **heavy**: the interface freezes during recompute and large assemblies get slow;
- **3D → 2D drawing is weak**: slow, updates all the time, loses dimensions when the model changes;
- **welded structures and sheet metal** are limited;
- **links between parts** are fragile and hard to manage;
- there is **no project management**: product structure, revisions and link control are left to the user.

## 2. Proposal

**Fenkra** is an open parametric 3D CAD with a **simple to intermediate** approach, with advanced modules
added later. Its pillars:

1. **Parametric sketches with user parameters and calculations.** Any dimension can be an expression;
   parameters can be local, part-level, assembly-level or from master geometry.
2. **Relational design + master geometry.** A *master* part or skeleton publishes geometry and parameters;
   derived parts link to it. Change the master and the parts follow.
3. **Links between parts with clear rules.** Every link has a state (active, frozen, broken), an update
   policy and shows up in a link manager.
4. **Features designed to be updated through links.** Every feature accepts geometry or parameters coming
   from another part as input, and updates when the link changes.
5. **2D and 3D in sync, but under user control.** Each drawing view is a block that can be **linked** to
   the 3D model or **locked**, so it does not recompute all the time.
6. **Parts list and properties in every module.** Every part and assembly has PN, description, material,
   part type and custom parameters, and these feed the drawing and the BOM.
7. **Minimalist interface** with features as complete as possible.
8. **Performance**: the interface never freezes; large assemblies have lightweight display modes.

## 3. Modules

| Module | Initial scope |
|---|---|
| **Solid Modeling** | Extrude, revolve, draft angle, path rib, pocket, hole, smart hole, parametric thread |
| **Complex Surfaces** | Loft, 3D curves, smooth continuity, zebra and deviation analysis. *Future:* control-point surfaces (subdivision style) integrated with solids |
| **Assembly and Mechanisms** | Classic geometric constraints, fixed and degrees of freedom, mechanism drives, threads between linked parts, view / context / edit modes |
| **Technical Drawing** | Lightweight; smart views, cuts, sections, dimensioning, 2D geometry and simple transforms; each view is a block linked to or locked from the 3D |
| **Sheet Metal** | Flanges (including edge flange and on surfaces), bends, flat pattern, fully parametrized and linked to master geometry |
| **Weldments** | Members on a skeleton, registrable profile libraries, joint/corner types, cut list |
| **Project Management** | Product structure, simple revisions with freezing, version history, link management |

**Common to all:** parameters and properties, links and relational design, BOM/parts list, integration with
2D drawing and the hardware library.

## 4. Target users

| Profile | Main need |
|---|---|
| Mechanical designer | Parts, assemblies, mechanisms and manufacturing drawings |
| Sheet metal shop | Parametrized sheet metal, flat patterns, drawings with bends |
| Metalwork / steel structures | Welded structures, cut list, weights |
| Small engineering teams | Product structure, revisions and link control without an expensive PDM |
| Maker / 3D printing | Fast modeling and mesh formats |

## 5. What sets it apart

- Real **parametric threads** (helical or cosmetic geometry), following standards and linked between parts:
  the tapped hole and the screw share the specification.
- A **public, editable library of hardware and profiles**: fasteners, structural profiles with dimensions,
  section properties and **weight per meter**, maintained by the community in an open format, with local
  company libraries on top.
- **Simple relational design**: master geometry, explicit publications and a link manager, without the
  fragility of loose references.
- **Drawings with locked or linked views**: light even in large projects.
- **Built-in project management**: revisions and product structure without a server.
- Lighter than FreeCAD; free and open, with no subscription and no mandatory cloud.
- Brazilian standards and profiles from the start (ABNT, national profiles).

## 6. Non-goals (for now)

- CAM / G-code generation
- Simulation (FEA, CFD) and dynamic mechanism analysis (forces, torques)
- Class-A surfaces and photorealistic rendering
- Reading closed native formats (SLDPRT, CATPart, F3D, IPT). Exchange goes through neutral formats.
- Multi-user PDM with a server, approval workflow and permissions
- Real-time / cloud collaboration
- BIM / architecture

## 7. Formats

| Type | Import | Export |
|---|---|---|
| 3D solid | STEP (AP203/214/242), IGES, BREP | STEP, IGES, BREP |
| 3D mesh | STL, OBJ, 3MF, PLY | STL, OBJ, 3MF |
| 2D | DXF, SVG | DXF, PDF (vector), SVG, PNG |
| Data | CSV, XLSX (parameters, BOM) | CSV, XLSX (BOM, cut list) |

DWG remains to be evaluated (see [open source reuse](../arquitetura/reuso-opensource.md) (in Portuguese)).

## 8. MVP scope

The strategy is to deliver **a working version of each module**, with a minimalist menu and few features,
each complete in its options. Before that comes the **shared foundation** (document, parameters,
properties, links, storage and revisions), because every module depends on it. Details in the
[roadmap](roadmap.en.md).

## 9. License

Proposal: **LGPL-2.1-or-later** for the code ([ADR 0003](../arquitetura/adr/0003-licenca.md) (in Portuguese)) and an open
data license for the public library ([ADR 0008](../arquitetura/adr/0008-biblioteca-publica.md) (in Portuguese)).

## 10. MVP success criteria

- One master geometry drives 3 derived parts; changing a master parameter updates parts, assembly and drawing.
- Tapped hole and library screw linked: switching M8 to M10 updates both.
- Simple mechanism assembly (e.g. slider-crank) moved by a drive.
- Sheet metal part with flanges, flattened and detailed in the drawing with a bend table.
- Welded structure with cut list and total weight on the drawing.
- Revision A frozen, revision B edited, both open side by side.
- A 1,000-component assembly navigable in view mode without freezing.
