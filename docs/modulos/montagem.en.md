# Assembly

[Português](montagem.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/montagem.md](../benchmark/montagem.md) (in Portuguese).

## ✅ Done

- **Insert component and fix** (Insert, fix) — `asm_inserir.rs`, `insercao.rs`: panel with thumbnails, part on the cursor, one copy per click, the first fixed at the origin (B262); AsmFix, editable/view modes.
- **Standard constraints** (Constraints) — MateCmd: Coincident, Contact, Distance, Angle, Parallel, Perpendicular, Auto, AlignOnce. Distance and Angle start with the current measurement; separate reverse alignment and reverse side (B71).
- **Snap points** (Constraints and joints) — `encaixe.rs`, `asm_encaixe.rs`: candidates of the face under the cursor with an axis system, the L key locks, 90° turn, reverse and offset with a formula (B99).
- **Preview and confirm** (Constraints and joints) — `proposta::Comando` solves on a copy; ghost at the final position, Enter accepts, Tab reverses, Esc cancels (B244, ADR 0018).
- **Conflict diagnosis** (Constraints and joints) — `conflito.rs`: with no solution, the preview turns red and points out the smallest set of conflicting constraints, in the panel, in the tree and in 3D; the panel shows the DOF before and after (B103, ADR 0046).
- **Cluster solver** (Constraints and joints) — `solve.rs`: the assembly splits into independent groups, and what is already locked together becomes a single body before the computation (B103, ADR 0046).
- **Symbols on the model** (Constraints and joints) — `simbolos.rs`, `asm_simbolos.rs`: anchored on the geometry, draggable dimension and arc, hide by type, grid for large assemblies (B245).
- **Assembly origin** (Tree) — `ORIGEM`, planes, axes and point used as references (B22, ADR 0018).
- **Manipulator** (Move and rotate) — `manipulador.rs`, `solve::liberdade`: reference, pivot, step, collision with scope, handles only for what the constraints allow, typed value (B261).
- **Subassembly from selection** (Subassembly) — extract_subassembly takes what is inside, reconnects to the node what links to the outside and reports the rest; inserir_de_volta undoes without loss (B73).
- **Live references** — `releitura.rs`: face by the clicked point, edge and vertex by the mesh, snap point by type and assembly geometry by identity. Applies to constraint, joint and pattern (B99, B263, B55).
- **Quick / smart constraint** (Quick constraint) — quick_options, after_view_quick.
- **Kinematic joints** (Joints) — AsmJoint, kin.rs; commands; automatic type, origin modes, alignment and Animate on creation (B260).
- **Joint limits** (Joints) — `kin.rs`, `asm_limites.rs`: Minimum, Current and Maximum per degree of freedom, a box per end that keeps the value, mark in the tree, arc, rail and the trajectory itself draggable in 3D. The solver enforces the range: command and drag stop at the end stop, without counting as a failure (B36).
- **Motion study** (Simulate) — `estudo.rs`, `asm_estudo.rs`: panel in the left column with a direct slider per degree of each joint (through the solver, no frames), laws in `t` and frames only for playback, time cursor, charts with axes and units, trajectory of a point in 3D and a list of what still needs a driver, attached to each joint and computed by a rank test (B121).
- **Weight and forces** (Simulate › Weight and forces): `dinamica.rs`, `asm_dinamica.rs`: motion with the mass of the parts, torque or force per joint, friction, end stop and contact between pairs; reaction, position and motor effort charts; `simular_mecanismo` in the API and in the AI connection, with the effort that holds it still (B673, ADR 0166).
- **Stress in the mechanism** ("Stress in the part" section of the motion study; `tensao_no_mecanismo` in the CLI and MCP): `tensao.rs`, the app `asm_tensao.rs`, the CLI `mecanismo.rs`: computes the stress of a part at the worst instant of the motion, at each impact and at the end stop, using joint forces and inertia; warns when the mesh is coarse for the wall. Decision in [ADR 0170](../arquitetura/adr/0170-tensao-a-partir-do-mecanismo.md).
- **Bar linkage** (Joints › Bar linkage): `barras4.rs`, `barras4_pecas.rs`, `asm_barras4.rs`: you give the output swing and the program samples proportions, shows the statistics and the best ones, moves the chosen one in 3D and creates the parts with eyes, pins and joints; planar, with crossed axes, or five bars with two motors; `quatro_barras` in the API and in the AI connection, with an HTML report (B674, ADR 0171).
- **Person using the design** (Ergonomics): `ergonomia/roteiro.rs`, `apoio.rs`, `pecas.rs`, `conferir.rs`, `relatorio_pessoa.rs`, `ergonomia_ui.rs`: a script of actions (walk, climb, open the door, lean, squat, kneel, go down) becomes motion with the foot and the hand held in place; the door moves on the same time cursor; checks collision, clearance, reach, balance, RULA and REBA for three bodies; PNG frames for video; `simular_pessoa` in the API and in the AI connection, with an HTML page in Portuguese (B676, ADR 0169).
- **Named positions** (Simulate › Positions) — `posicoes.rs`, `asm_posicoes.rs`: joint and dimension values with transition time, order, update and reorder; play and slider along the path; export `animacao.csv` and one image of the 3D area per frame (B123).
- **Mechanical couplings** (Gear, rack, pulley, cam) — MateKind Gear/RackPinion; couplings; test came_e_seguidor.
- **Degrees of freedom** (DOF in the tree) — dof_per_comp; badges in the tree.
- **Component pattern** (Pattern) — `repeticao.rs`, `asm_repeticao.rs`: direction by edge, axis or face, By holes, several components, second direction, ghosts, arrow and marks to skip (B263).
- **Interference and collision** (Interference) — `interferencia.rs`, `asm_interf.rs`: own panel, scope, coincidence, subassembly as a single part, highlight of the common volume, ignored ones saved in the assembly (B264); collision while dragging.
- **Clearance and envelope** (Joints): `varrido.rs`, `asm_varrido.rs`: sweeps a joint and shows the smallest clearance per position in a clickable chart; merges the positions into a light mesh stored in the assembly, with an out-of-date warning and saving as STL (B122, ADR 0141).
- **Large assemblies** — `lod.rs`, `view.rs::compor`, `instancias.rs`, `asm_fundo.rs`: copies share the mesh on the GPU, up to three levels of detail chosen by the on-screen error, composition off the interface thread and a simplified version per component (B125, ADR 0053).
- **Exploded view** (Display) — `display.rs`, `asm_exibicao.rs`: panel with States, Explosion and Animation; reorderable step list (linear, radial, automatic spacing, suppressible), the manipulator arrow creates the step, automatic dotted lines that carry over to the drawing, draggable keyframes (B286).
- **Fastener set** (Fasteners) — `conjuntos.rs`, `asm_conjunto.rs`: a command in the tree that drives several stacks, with free stacks under the head and on the counter-head side, targets by hole, point or vector, diameter rules by color and a fence in the view (B375, ADR 0078).
- **Fastener strength** (Fasteners › Fastener set › Strength): `prendedores.rs`, `prendedores_conta.rs`, `asm_prendedores.rs`: the force in each bolt or rivet comes from the assembly equilibrium (weight, external load, motion, impact); diameter, class, thickness, hole and edge distance are read from the model; tension, shear, both together, bearing, tear-out and slip with the calculation and its source, a colour per state in 3D and the smallest size that passes. Swapping the bolt redoes the calculation; missing data comes out as not checked. `criar_prendedores` and `verificar_prendedores` in the API and in the AI connection (B678, ADR 0172).
- **Fastener row** (Fasteners): `fileiras.rs`, `asm_fileira.rs`: rivets, pins with collar or screws along an edge or curve, on a flat or curved face, with the axis along the normal, hole in the parts crossed, length from the thickness, staggered rows and skipping a single one. Family, size, length and stack are swapped in the Fastener wizard (B621, ADR 0122). Pilot or final stage per part, opposite edge, other guides, stations on ribs, editing by group and collision and tool check: `fileira_estacoes.rs`, `fileira_confere.rs` and `asm_fileira_extra.rs` (ADR 0151).
- **Tangent and width** (Constraints): `tangencia.rs`: cylinder resting on a plane or on another cylinder, with the radius reread from the part; item centered between two faces, which stays centered when the width changes (B615).
- **Mirror component** (Insert): `espelho.rs`, `asm_espelho.rs`: copy on the other side of a face or plane, with the same file if the part is symmetric or with the opposite part linked to the original (B615, ADR 0131).
- **Quick constraint** (Constraints): `asm_cmd.rs`: two clicks save the constraint with the type of the pair; on conflict the panel stays open (B497).
- **Reuse pattern** (Insert): `reuso.rs`, `asm_reuso.rs`: the component attached to a hole is mounted in the other holes of the pattern, with the constraints reread in each (B497).
- **Free degrees** (component menu): `graus.rs`, `asm_graus.rs`: the remaining rotations and slides, with the axis, and the constraint that removes each one (B498).
- **Number by tree order** (Parts list): `bom.rs` (`itens_pela_arvore`): the item is the position in the tree, in the list and in the balloons; fixed numbers are kept (B498).
- **Update on demand** (Constraints): `solve.rs::conferir`: nothing moves until Update; pending ones are marked in the tree; saved in the assembly (B497).
- **Bill of materials (BOM)** (BOM) — AsmBom; item numbering.

## 🟡 Partial

- **Part in context and links** (Part in context, copy geometry) — AsmNewPart, AsmLink; links with state, per-link policy, live transformation and acyclic graph in `links.rs` (B70, ADR 0013); parts are not 100% editable while seeing the others (DR-31). `DR-31`
- **Assembly features** (Cut through part, hole between parts) — AsmFeat(0/1) cuts only the shape shown in the assembly: it does not record a hole in the parts, does not enter the hole_table or Fasteners; position only by click, default Ø 6. `B57`
- **Selection and editing in the tree** (Assembly tree) — Ctrl, Shift and Alt; hide, delete and isolate apply to the selection (B22). `DR-32`
- **Automatic fasteners** (Fasteners, Fastener wizard) — preencher_furos: screw/washer/nut stack with constraints (B29) and rotation lock, 0 DOF by default (B62); `pilhas.rs`, `asm_fixadores.rs`: recomputable stack linked to the hole, table, manual point and diagnosis per point (B98, ADR 0034). `B51`
- **Publications and references in the assembly** (Assembly geometry) — `geometria.rs`, `publicacoes.rs`, `releitura.rs`: sketch, point, axis and plane in the assembly system, skeleton part and publications. Constraint and joint attach directly to this geometry and follow it when it changes. `B55`
- **Edit part in context** (Edit part (workbench switch)) — edit_part switches to the Solids workbench; other parts only as edges; Back always saves; links without state. `B54`

## ❌ Not there yet

- **Advanced constraints** (—) — No width, symmetry or path; limits exist in joints, not in Distance and Angle. `BM-MON-01`
- **Bolted connection** (—) — Fasteners only fill already existing holes. `B58`
