# Roadmap — Fenkra

[Português](roadmap.md) · **English**

> Phases are an order of priority, not a calendar. Strategy: **solid foundation first**, then **a working
> version of each module** with a minimalist menu and features complete in their options.

## Where we are (2026-10-29, alpha.26)

| Phase | Status |
|---|---|
| 0 — Specification | done (requirements, ADRs); the sheets in `specs/` fell behind |
| 1 — Foundation + Solids | almost all done; robust topological naming (ADR 0010) and Python API are missing |
| 2 — MVP of the modules | every module has a working version; gaps in the [checklist](../requisitos/checklist.md) (in Portuguese) |
| 3 — Deepen | in progress: hem, stamps, couplings, exploded view, GD&T already done |
| 4–5 | not started |

The next work comes from the [backlog](../backlog/backlog.md) (in Portuguese) (design review +
[benchmark](../benchmark/README.md) (in Portuguese)).

## Phase 0 — Specification (done)
- Vision, requirements, ADRs
- Feature sheets for phase 1
- Public library schema and first data (threads, materials)

## Phase 1 — Foundation + Solid Modeling
The foundation is used by every module and cannot be redone later.
- Core: document, **tree (Origin, References, Parameters, folders, body collectors) and command timeline**, incremental background recompute, undo
- Persistent topological naming ([ADR 0004](../arquitetura/adr/0004-naming-topologico.md) (in Portuguese))
- **Parameters, expressions and properties** (PN, description, material, type, custom)
- **Master geometry, publications and links** with a manager ([ADR 0006](../arquitetura/adr/0006-links-e-projeto-relacional.md) (in Portuguese))
- Folder-based project with automatic versions ([ADR 0009](../arquitetura/adr/0009-projeto-e-revisoes.md) (in Portuguese))
- Library: threads, materials ([ADR 0008](../arquitetura/adr/0008-biblioteca-publica.md) (in Portuguese))
- Minimalist interface, own viewport
- 2D sketch with solver
- **Solid Modeling**: extrude, revolve, pocket, draft, path rib, hole, smart hole, parametric thread, fillet, chamfer
- STEP / IGES / STL / 3MF

## Phase 2 — One version of each module (MVP)
- **Technical Drawing**: views as linked/locked blocks, cuts, sections, dimensions, 2D geometry, BOM, PDF/DXF
- **Assembly and Mechanisms**: constraints, joints, fixed/DOF, drives, threads between parts, view/context/edit modes
- **Surfaces**: 3D curves, loft, fill, trim/sew, zebra and deviation
- **Sheet Metal**: base flange, edge flange, bend, reliefs, flat pattern
- **Weldments**: members, profile library with weight, joints, cut list
- **Project Management**: product structure, frozen revisions, link management, packaging
- Library: structural profiles, fasteners, sheets
- 3D sketch, patterns, shell, booleans, Python API

**End of MVP:** the success criteria in the [vision](visao.en.md#10-mvp-success-criteria).

## Phase 3 — Deepen the modules
- Sheet metal: contour flange on surfaces, hem, stamps, convert solid to sheet metal
- Welds: gussets, end caps, beads and symbols
- Assembly: couplings (gear, rack), dynamic collision, exploded view, automatic fasteners
- Drawing: GD&T, 2D blocks, 2D constraints
- Surfaces: blend, curvature maps
- Management: visual revision comparison, locking in a shared folder

## Phase 4 — Ecosystem
- Library: machine elements, community editing through the interface
- Level 3 mesh → solid, bar nesting optimization, DWG (evaluate)

## Phase 5 — Advanced
- Control-point surfaces (subdivision style) integrated with the B-rep
- Other modules on demand (CAM, simulation, BIM — non-goals today)
