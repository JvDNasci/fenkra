# Development

[Português](desenvolvimento.md) · **English**

How to build, test, release and version Fenkra (Rust + OpenCASCADE 8.0.1).
What already exists in each module is in the [checklist](requisitos/checklist.md) (in Portuguese) and in the [module](modulos/README.en.md) files.

## How to build and run (Windows)

Prerequisites (once):

1. Visual Studio with the **Desktop development with C++** workload (MSVC).
2. Rust (rustup, toolchain `stable-x86_64-pc-windows-msvc`).
3. OpenCASCADE through vcpkg in `C:\dev\vcpkg`:

```bash
git clone https://github.com/microsoft/vcpkg.git C:/dev/vcpkg
```

```bash
C:/dev/vcpkg/bootstrap-vcpkg.bat -disableMetrics
```

```bash
C:/dev/vcpkg/vcpkg.exe install opencascade:x64-windows-release
```

Another location: set the `OCCT_ROOT` variable to the `installed/<triplet>` folder.

4. openNURBS, to read and write 3DM (B211, ADR 0090). The source is not kept in the repository; download the
   pinned version once, from the repository root:

```bash
python -I scripts/baixar_opennurbs.py
```

The script clones the official repository at the pinned commit and keeps only the library sources in
`third_party/opennurbs` (outside git). The `fenkra-3dm` `build.rs` looks in `FENKRA_OPENNURBS` and then in
`third_party/opennurbs` of this folder or any folder above it, so the worktrees in `.claude/worktrees` use
the copy at the root. The first build takes about 4 minutes with 2 jobs; after that, changing only the
bridge does not rebuild openNURBS. Without the source, Fenkra builds without 3DM and importing a 3DM file
tells you how to get openNURBS.

Run:

```bash
cargo run -p fenkra-app --release
```

Tests:

```bash
cargo test --workspace
```

## Tests

- Tests are `#[test]` inside each crate (e.g. `tests_aba_curva` in `crates/fenkra-solidos/src/lib.rs`).
  The pattern is to build the document in code, recompute and check **status Ok, volume, bounding box**
  and, for sheet metal, the **folded and flat** state.
- Run one group: `cargo test -p fenkra-solidos aba_`.
- The start screen has examples that are also tested (`exemplos_recalculam_sem_erro`).

## Automation without the interface

`fenkra-cli` runs part commands with JSON output, and `fenkra-mcp` is the local server for agents. The contract is in
[formatos/api-json.md](formatos/api-json.en.md), and the server guide in [automacao/mcp.md](automacao/mcp.en.md).

```bash
cargo test -p fenkra-cli -p fenkra-mcp
```

The Python API test runs along, if `python` is in the `PATH`.

## Opening a file from the command line

`fenkra-app <file>` opens a `.fkp` (part), `.fka` (assembly) or `.fkd` (drawing) on startup, and it is what
the system passes on double-click when the extension is associated with the program. A part opens in the
workbench of its content (sheet metal, structural, freeform, surfaces or solids). Options such as `--seguro`
may come along; `.fkv` has its own path (`--abrir-fkv`).

## Environment variables for testing the app

Any `FENKRA_DEMO*` variable (as well as `FENKRA_ABRIR`, `FENKRA_BANCADA`) makes the app **not save** the
user preferences. Values are read literally, in Portuguese; command, theme and object names are the
internal ones.

| Variable | Effect |
|---|---|
| `FENKRA_DEMO_EXEMPLO=n` | opens example n (0–6) from the start screen |
| `FENKRA_DEMO_CAMERA=yaw,pitch,fator` | rotates the camera on the first framing (degrees, degrees, distance × framed) — reproducible captures |
| `FENKRA_DEMO_LEVE=1` | shows the lightweight mode suggestion box (example reasons) |
| `FENKRA_DEMO_RELATORIO=1` | shows an example crash report, without saving anything |
| `FENKRA_DEMO_INICIO=1` | shows the start screen |
| `FENKRA_DEMO_ANIMAR=1` | animates the start screen even with Windows animation effects turned off (B455) |
| `FENKRA_DEMO_TEMA=<nome>` | uses the theme (Escuro, Claro, NeoTech Minimalista…) |
| `FENKRA_DEMO_IMPORTAR=<arquivo>` | opens the import panel with the file; `FENKRA_DEMO_IMPORTAR_OK=1` confirms by itself |
| `FENKRA_DEMO_INVALIDO=1` | every body counts as invalid in the validity check (B413): the tree shows the "invalid solid" warning on each command that touches a body |
| `FENKRA_DEMO_DEFEITO=n` | with automatic confirmation, also highlights defect n of the report |
| `FENKRA_DEMO_PASTA=<pasta>` | saves the parts of an imported set in this folder without asking; a part with no file also saves into it, without opening the dialog |
| `FENKRA_DEMO_ABRIR=<caso>` | with `FENKRA_DEMO_ASM=1`, walks the round trip between the assembly and the active part, one step per settled computation: `ida` (active part with the assembly around it), `volta`, `suja` (the question on returning), `editada` (edit, save and return) and `ausente` (the part file disappeared) |
| `FENKRA_DEMO_ASM=inserir_mouse` | only the Insert part panel, with no fixed cursor, with a `barrada` part (command in error) in the folder; clicks come from `FENKRA_DEMO_PAINEL`, through the real mouse path |
| `FENKRA_DEMO_ASM=inserir_fora` | "Part from outside the project" warning (B445): project with a `placa.fkp` and the same part coming from an external folder, with the name that will change to `placa_2.fkp` |
| `FENKRA_DEMO_EXPORTAR=iges` | opens the export panel (`iges` or another value for STEP) |
| `FENKRA_DEMO_EXPORTAR_PMI=grafico` | with `FENKRA_DEMO_EXPORTAR`, opens in STEP AP242 with the PMI mode (`nenhum`, `grafico` or `ambos`) |
| `FENKRA_DEMO_VISUALIZACAO=1` | opens the Export visualization panel (B365); `FENKRA_DEMO_VISUALIZACAO_ARQUIVO=<arquivo>` saves on clicking Export without opening the dialog; `FENKRA_DEMO_VISUALIZACAO_RA=1` opens in augmented reality (B184), and then the file is the folder |
| `FENKRA_DEMO_DEFORMACAO=1` | turns on "Show deformation" (B579): the curved bend line flange is painted by free edge deformation and the legend opens; use with `FENKRA_ABRIR=<arquivo>` (e.g. `docs/pesquisa/asa/nervura.fkp`) |
| `FENKRA_DEMO_CHAPA`, `_EST`, `_SUP`, `_ASM`, `_PMI`, `_DWG` | opens the example of each workbench |
| `FENKRA_DEMO_ASM=<nome>` | example assembly with: `mec` (mechanism), `cmd` (constraint with ghost), `junta` (automatic joint), `simbolos` (dimension and joint on the model), `manip` (manipulator on a hinge), `limites` (arc and rail of a chosen joint), `limites_cmd` (limits while creating the joint), `conflito` (proposal with no solution, with the constraint pointed out), `exibicao`, `explosao` and `explosao_anim` (display panel on each tab), `duzentas` (200 constraints), `inserir` and `inserir_vazia` (part on the cursor), `interf`, `interf_oculta` and `interf_transparente` (interference highlight), `repeticao` (ghosts and marks), `fixadores` (wizard), `conjunto` (hardware set box with a stack of five items, targets by hole, point and vector), `conjunto_regras` (with the per-color rule registry), `conjunto_cerca` (fence drawn over holes and points), `encaixe` (snap points), `grade<N>` (N identical parts), `bom_config` (parts list with the PN of each configuration and the error of a nonexistent one), `subproduto` (B439: subproduct with the Tampa part next to the plates, saved in `conjunto.fka` so the mouse test can open it from the command line) |
| `FENKRA_DEMO_ESTUDO=<caso>` | with `FENKRA_DEMO_ASM=mec`, motion study in the column (B121, B123): `falta` (rotation without a driver marked in 3D), `forcas` (the free mechanism with the weight of the parts and the reaction charts), `tensao` (the same, then the stress in the moving part), `posicoes` (three recorded positions, path played and stopped midway, with trajectory and charts), `exportar` (the same, exporting to `FENKRA_DEMO_EXPORTAR_ANIMACAO=<pasta>`, which receives `animacao.csv`, `quadro_NNNN.png` and `pronto.txt`) |
| `FENKRA_DEMO_ASM=grade<N>` / `variado<N>` / `inserir_limite` | N identical parts; N different parts (none shares a mesh); part in hand with a low triangle ceiling, to see the offer of the simplified version |
| `FENKRA_DEMO_ASM=perdida` | constraint whose face disappeared from the part, already selected: ⚠ in the tree, LOST badge and the Re-anchor button |
| `FENKRA_MEDIR_QUADROS=<arquivo.csv>` | records the CPU time of each frame, the heavy phases and the bytes sent to the GPU (B125, B259) |
| `FENKRA_MEDIR_QUADROS=<arquivo.csv>` (B347) | in addition to the above, records the interval between frames (`intervalo_ms`), the interface total (`ui_total_ms`) and each frame step (`etapa_<nome>_ms`: `pre_*`, `top`, `paineis`, `viewport`, `vp_*`, `cena`...); a step that goes over 2 or 3 ms in an idle app is the suspect |
| `FENKRA_SEM_CACHE_FORMAS=1` / `FENKRA_CACHE_FORMAS=<pasta>` | (B393, ADR 0085) turns off the part shapes and assembly view lines saved on disk (`%LOCALAPPDATA%\Fenkra\formas`), or changes their folder |
| `FENKRA_MEDIR_QUADROS=<arquivo.csv>` (B259) | in addition to the above, each interface pass records `parede` (ms), `cpu_thread` (ms the interface thread ran in it) and `ocioso_sistema` (idle fraction of the machine); `python -I scripts/benchmark/quadros_longos.py <arquivo.csv> [limite_ms]` lists the frames above the limit and says whether the cause was the program, a busy system or waiting (see `docs/pesquisa/quadros-longos-do-kart.md`) |
| `FENKRA_DEMO_GIRAR=<graus por quadro>` | rotates the camera by itself on each frame, like a continuous drag, to measure the frame in motion (use with `FENKRA_MEDIR_QUADROS`) |
| `FENKRA_MEDIR_FIM=<n>` | closes the program after n frames |
| `FENKRA_MEDIR_GPU=1` | with `FENKRA_MEDIR_QUADROS`, waits for the GPU after the viewport and records `gpu_vp_ms` (removes the CPU/GPU parallelism, so the measured frame time goes up) |
| `FENKRA_DEMO_EFEITOS=desligados\|rapido\|equilibrado\|alto\|sem_pbr` | (B139) forces the view effects (soft shadow, occlusion, PBR) for before/after captures and measurements |
| `FENKRA_DEMO_CENA=chao\|reflexo\|luz\|cores\|panoramica\|camera` | (B182) opens the scene panel with an example scene: floor, floor with reflection, fixed colored light, body and face appearances, generated panoramic image, or camera saved and restored after rotating the view |
| `FENKRA_DEMO_ABA=<n>` | opens the command panel already on tab n (the first is 0), for captures without a mouse |
| `FENKRA_DEMO_DOBRA=1` | rectangular tube bent in a U in the Structural workbench; with `FENKRA_EDITAR=Membro` opens the bend node panel |
| `FENKRA_DEMO_FORMA=<modo>` | opens a dome being edited in the Freeform workbench; `gaiola`, `liso`, `laco`, `tangencia`, `suave` (influence circle), `selecao` (selected loop), `vinculos` (pinned nodes and dimension) and `perdido` (deleted parent) change what shows; `converter`, `g0` and `g2` open the conversion report; `anel` opens the Ring primitive |
| `FENKRA_DEMO_DOBRA=1` | rectangular tube bent in a U in the Structural workbench; with `FENKRA_EDITAR=Membro` opens the bend node panel. With `canto`, `v` or `multiplo` instead of 1, both bends use a V with radius, a plain V or a multiple V (tube closed in 3D) |
| `FENKRA_DEMO_FOLGA=<dobra>,<solda>` | (B442) with `FENKRA_DEMO_DOBRA=v`, `multiplo` or `canto`, fills in the bend gap and the weld gap of both bends, in mm (for example `2,1`) |
| `FENKRA_DEMO_ASM=<nome>` | example assembly with: `mec` (mechanism), `cmd` (constraint with ghost), `junta` (automatic joint), `simbolos` (dimension and joint on the model), `manip` (manipulator on a hinge), `duzentas` (200 constraints) |
| `FENKRA_DEMO_MALHA=<modo>` | adds a wavy mesh body to the part and opens the command: `importar`, `reparar` (open cap), `decimar`, `booleana`; `solido` and `facetado` (B169) bring the mesh of a plate with a hole and rounded edges and open Mesh to solid in primitive or faceted mode |
| `FENKRA_DEMO_IMPRESSAO=1` | opens print preparation with the part open; instead of 1, `analise` (high limits, so the map appears), `compensar`, `dividir`, `miolo` or `vigas` apply the recipe by themselves; `FENKRA_DEMO_IMPRESSAO_ARQUIVO=<arquivo>` saves the 3MF without asking |
| `FENKRA_EXIBIR=inclinacao\|isofotas\|dfm` | opens directly in the analysis mode (besides `zebra` and `curvatura`); with `dfm`, `FENKRA_DEMO_DFM=<parte do nome do perfil>` chooses the process (`fresagem`, `chapa`, `inje`, `3d`), turns on the thickness map and sweeps by itself |
| `FENKRA_DEMO_ANALISE=<lista>` | (B180) adjusts the surface analyses, comma-separated items: `corte:<eixo 0-2>:<posição 0-1>` turns on the cut plane with the porcupine plot, `inverte`, `sem_pente`, `faixas:<n>`, `eixo:<n>` and `reflexo` (zebra), `linhas:<n>` and `luz:<0-3>` (isophotes), `curv:max\|media\|gauss\|min` (curvature map) |
| `FENKRA_DEMO_SAIDA=faixa\|classe\|particao` | (B197, B129: `particao` also turns on the parting line and surface) with `FENKRA_EXIBIR=inclinacao`, paints each face by the range of the worst draft angle or by class (cavity, core, side, ambiguous), with the undercut in error and the count in the panel |
| `FENKRA_DEMO_PLASTICO=1\|avancado\|aviso` | (B198) puts the first factory plastic rule on the part and opens the Plastic rule panel; `avancado` turns on advanced mode; `aviso` lowers the maximum wall to 2.2 mm (with `FENKRA_DEMO_EXEMPLO=2`, the 2.5 mm shell warns in the tree) |
| `FENKRA_DEMO_DWG=1` with `_ALCA`, `_DIALOGO`, `_CENTROS`, `_TABELA`, `_SIMBOLO`, `_ESBOCO`, `_INSPECAO`, `_AUTO` | example drawing already in the state to capture: `_ALCA=corte\|detalhe\|projetada\|arrastando` (selected view with handles; `arrastando` fakes dragging the top view, with alignment line and distance to the neighbor), `_DIALOGO=novo\|exportar\|cota`, `_CENTROS=simples\|linear\|circular\|todos`, `_TABELA=1` (without the Thread column, with tags and row A2 highlighted), `_SIMBOLO=rug\|solda`, `_ESBOCO=colocar\|vista\|folha` (B352: command armed, or example sketch being edited, attached to the first view or loose on the sheet), `_INSPECAO=1|medido|pmi` (B117: inspection balloons on and the characteristics table on the sheet; `medido` with two measurements, one out; `pmi`, with `FENKRA_DEMO_DWG=importar`, imports the plate's PMI and shows the 3D number on the sheet), `_AUTO=1` (B144: empties the example and runs the automatic drawing on a new sheet), `_BALOES=1|auto` (B149: split balloons, with quantity, nodes and shapes, half dimension, arc dimension and multi-line roughness; `auto` arms the Automatic balloons command) |
| `FENKRA_DEMO_DWG=conjunto` / `setas` | (B412) the view set at 2:1 scale on an A1 sheet, without views overlapping; (B370) note with three arrows, one attached to the model, selected to show the handles (circle at the tip, square at the start). With `FENKRA_DEMO_ARQUIVO=<.fkd>` the kart drawing shows the assembly projection in the background, with the progress bar and the Cancel button (B427) |
| `FENKRA_DEMO_DWG=carimbo` / `carimbo_ligado` / `carimbo_tabelas` / `camadas` / `destaque` | (B602) check of the title block imported from a DXF built in code, with linked suggestions and with ready tables; (B607) layer manager and a set of five plates with the middle one highlighted |
| `FENKRA_DEMO_FOLHA2D=<arquivo>` / `1` | (B211) opens a DXF, DWG or SVG as a drawing, like Open in technical drawing; with `1`, first saves a test DXF (outline, center hole, hidden arc, thin axis and text on an A3) and opens it |
| `FENKRA_DEMO_EXTERNOS=1` | (B211) opens the settings on the External programs page, with the LibreDWG folder and whether `dwg2dxf` and `dxf2dwg` were found |
| `FENKRA_DEMO_JANELA=ocultar_pasta\|ocultar_corpo\|ponto_referencial` | (B16, B24) sketches of the first body in a hidden command folder; the first body hidden (its sketches disappear with it); point on the YZ plane selected, with the triad arrows |
| `FENKRA_DEMO_JANELA=controle_visual\|menu_janela\|opcoes_mouse` | (B440) visual control (projection, style, hide and show, hidden environment) or the Window menu in a fixed window; `opcoes_mouse` opens the settings in navigation with the profile table, chosen by `FENKRA_DEMO_NAV=<nome gravado>` (e.g. `MeioGira`) |
| `FENKRA_DEMO_JANELA=nova_pasta` | (B24) two new points grouped by "Selected → new folder" inside the existing geometry folder (use with `FENKRA_DEMO_EXEMPLO=0`) |
| `FENKRA_DEMO_JANELA=filete_regra` | (B95) box with rounded corners with a fillet that records the "tangent" rule from a top edge, with the fillet panel open |
| `FENKRA_DEMO_JANELA=saida_regra` | (B95) 8° draft recorded by the "tangent" rule from a wall of the rounded-corner box; panel open with the rule and "Release the rule" |
| `FENKRA_DEMO_JANELA=espessura_regra` | (B95) 2 mm thickness recorded by the "tangent" rule from a wall of the rounded-corner box: walls and corners thicken together; panel open with the rule |
| `FENKRA_DEMO_JANELA=aplicar_continuar` | (B20) new fillet open, with "Apply and continue" in the command bar |
| `FENKRA_DEMO_JANELA=ajuda_f1` | (B60) the command Help window that F1 opens over the button, here the Fillet one |
| `FENKRA_DEMO_JANELA=reparo_candidatas` | (B15) shell with the lost face (point 3 mm above the top) and the Repair assistant open, with the candidates numbered in 3D (use with `FENKRA_DEMO_EXEMPLO=0`) |
| `FENKRA_DEMO_JANELA=passo_a_passo` | (B59) two clicks on ◀ in the status bar: the work object goes back two commands (tree, status bar and part at the same position; use with `FENKRA_DEMO_EXEMPLO=0`) |
| `FENKRA_DEMO_JANELA=scan` | (B59) Scan mode on, looking at the part at the first solid command; the status bar says how far and keeps the work object |
| `FENKRA_DEMO_SECOES=1` | (B130, B305) with `FENKRA_DEMO_PROJETO=1`, opens with the Branches and merge, Quality details and Profile rules sections of the project panel already expanded |
| `FENKRA_DEMO_COMPARAR=1` | (B237) opens Compare with a target, using as target the same part with the first parameter 5% larger: measurements, holes by diameter, distance map and marks |
| `FENKRA_DEMO_ACESSO=1` or `gerada` | (B136) Stair and guardrail command open next to a platform, with the line preview in 3D; `gerada` already puts the two-flight stair (4.4 m) in the part, without the panel |
| `FENKRA_DEMO_TUBULACAO=<rota\|conexoes\|isometrico\|chicote\|molde>` | (B127, B128, B138, B574) part with pipe route, slot and harness, and the Piping and harness command open on the requested tab |
| `FENKRA_DEMO_FOTO=<arquivo.png>` | captures the window after 9 s and closes the program |
| `FENKRA_DEMO_CATALOGO=<pasta>` | photographs every command in the registry and the family menus, one process per command, in `<pasta>/<bancada>/<icone>.png` and `menu_<familia>.png`, with `indice.json` (name, explanations, panel, warnings, and why nothing opened). Running again resumes what is missing. It opens no file dialog. `FENKRA_DEMO_CATALOGO_GRUPO=<bancada>[,<bancada>]` limits it to the listed folders. Run with APPDATA, LOCALAPPDATA and USERPROFILE in a temporary folder |
| `FENKRA_DEMO_PROXIMO=1` | (B441) with a part open, shows the suggested next commands in the bottom bar, as if the last item had just left the Sketch command |
| `FENKRA_DEMO_ARVORE=solta` | (B447) tree undocked and shifted right and down: it is clipped by the column edge, without drawing over the 3D area |
| `FENKRA_DEMO_PROPRIEDADES=1` | (B435) opens the Properties panel of the open command (name, state, suppressed, suppress when, appearance and the inputs table) or, with no command, the part properties with the model information |
| `FENKRA_DEMO_SETA=1` | (B433) with a command open, shows the left column as it looks after clicking the arrow: the tree in place of the fields, with Finish and Cancel in view |
| `FENKRA_DEMO_POLIMENTO=<caso>` | opens a surface polish test part (B346): `esfera`, `cilindro`, `toro`, `superficie` (double curvature panel), `filete`, `bolso`, `filete_sup` |
| `FENKRA_DEMO_QUALIDADE=<desvio>,<ângulo>` | forces the working mesh, for example `0.02,45` (the coarsest accepted); `FENKRA_EXIBIR` also accepts `sombreado` and `render` |
| `FENKRA_DEMO_SEM_POLIMENTO=1` | does not request the screen mesh, for comparison; `FENKRA_DEMO_GIRO=<graus por quadro>` rotates the camera nonstop, to measure the frame with `FENKRA_MEDIR_QUADROS` (the `placa` phase holds the GPU time) |
| `FENKRA_DEMO_PMI=setas\|setas_painel\|cordao\|capturas` | (B368, B369) note with one arrow to each side and the arrow starts visible; the same with the note panel open (Arrows section); z5 weld with a thickened bead; two notes chosen together in the tree and three captures |
| `FENKRA_DEMO_PMI=empilhamento` | (B126) four chained dimensions on the plate (one in H7) with the tolerance stack panel open: worst case, RSS, Monte Carlo and contribution |
| `FENKRA_DEMO_PMI=consultor` | (B38) flatness with a datum and Ⓜ and perpendicularity without a datum: the advisor labels next to the frames, with what to do and the fix button |
| `FENKRA_DEMO_PMI=cmd_<n>` | (B185) arms annotation command n like the button (0 linear, 1 radius, 2 diameter, 3 angle, 11 ordinate, 12 arc, 13 chain, 14 baseline, 15 feature callout, 17 smart dimension), on the plate without annotations; with `FENKRA_DEMO_PAINEL=clique:x,y;pairar:x,y` the targets are picked through the mouse path and the capture shows the ghost with the value |
| `FENKRA_DEMO_PMI_INSPECAO=1` | (B117) 3D PMI inspection balloons on, with the same number the sheet gives to what came from 3D |
| `FENKRA_DEMO_PMI_ESQUEMA=mm\|geo\|aplicado` | (B192) opens the automatic dimensioning scheme on the part: `mm` in Plus/Minus mode, `geo` in Geometric, `aplicado` applies Plus/Minus and reopens in Geometric (preview with the ones being removed struck through) |
| `FENKRA_DEMO_FUNDO_MOUSE=0.7,0.3` | (B605) shows the background glow as if the mouse were at that fraction of the view |
| `FENKRA_DEMO_PMI=sobrepostas` | (B405) two notes and one legend at the same anchor and offset: the labels move down until they stop overlapping |
| `FENKRA_DEMO_PMI=angulo\|chamada\|alcas` | builds a single annotation and leaves it selected: angle between planes with the arc handle, note with three leaders and two vertices (with `FENKRA_DEMO_CAMERA=yaw,pitch,fator` the crossing-leader warning appears), radius and note with the position handle |
| `FENKRA_DEMO_JANELA=<nome>` | opens on the second frame what only the mouse would open: `salvar_como`, `empacotar`, `reparar` (save the part in a temporary folder with two links), `salvar_como_novo` (B460: Save as on a never-saved part; with `FENKRA_DEMO_PASTA` saves there without a dialog), `liberar` (with `FENKRA_DEMO_PROJETO=1`; creates an assembly that uses the part), `resumo` (with `FENKRA_DEMO_EST=1`), `roda`, `roda_editor`, `tabela`, `pmi_barra` and `pmi_fcf` (with `FENKRA_DEMO_PMI=1`), `pmi_baloes` (with `FENKRA_DEMO_ASM=1`: automatic balloons dialog) and `pmi_legenda` (3D legend dialog), `daltonico` (turns on the color-blind safe palette) |
| `FENKRA_DEMO_JANELA=<nome>` | opens on the second frame what only the mouse would open: `salvar_como`, `empacotar`, `reparar` (save the part in a temporary folder with two links), `liberar` (with `FENKRA_DEMO_PROJETO=1`; creates an assembly that uses the part), `resumo` (with `FENKRA_DEMO_EST=1`), `roda`, `roda_editor`, `tabela`, `pmi_barra` and `pmi_fcf` (with `FENKRA_DEMO_PMI=1`), `daltonico` (turns on the color-blind safe palette), `config_navegacao` (B322: Settings on the navigation page, with the 3D mouse and button 2 bound to Fillet), `face` (picks the top face of the first body, to see the highlight outline), `sketch_publicar` (sketch with rectangle, line and point already published from the sketch menu), `curvas_ligadas` (three curves linked from another part, the middle one selected) and `concluir` (opens and finishes the last command, to check that nothing stays selected) |
| `FENKRA_DEMO_JANELA=roda_face` | (B372) picks the top face of the first body and opens the wheel: the content follows the workbench and the selection (with `FENKRA_DEMO_CHAPA=1`, the sheet metal wheel with a face) |
| `FENKRA_DEMO_JANELA=gerenciador` | (B378) the Save and export manager; with `FENKRA_DEMO_DWG=1` the drawing rows are active |
| `FENKRA_DEMO_JANELA=peca` | (B408) the part Properties panel, the same one that opens when clicking the part name at the top of the tree; `FENKRA_DEMO_MATERIAL=<nome>` chooses the material (a name outside the table shows the warning) |
| `FENKRA_DEMO_SIMULAR=<protanopia\|deuteranopia\|tritanopia>` | with `FENKRA_DEMO_FOTO`, saves the capture as that vision would see it |
| `FENKRA_DEMO_DICA=<ícone>` | (B278) draws the command's layered tooltip pinned, already on layer 2 (GIF from the pack or program animation) |
| `FENKRA_DEMO_DICA_CAMPO=<rótulo>` | (B278) draws the numeric field tooltip pinned: its own text, unit and dimension figure |
| `FENKRA_DEMO_FURO=<escareado\|contrafurado\|simples>` | (B360) changes the type of the holes of the open part; with `FENKRA_DEMO_EXEMPLO=0` and `FENKRA_ABRIR=<nome do furo>`, shows the type fields right below it |
| `FENKRA_DEMO_CHAPA=aba` or `abaerro` | with `FENKRA_EDITAR=AbaUnificada`, opens the unified flange command (the second one with out-of-range values); `FENKRA_DEMO_ABA=<n>` chooses the panel tab; `FENKRA_DEMO_MODO=2`, `3` or `4` switches the flange to curve, profile or surface mode |
| `FENKRA_DEMO_CHAPA=canal` | U channel without a sheet metal command and Convert to sheet metal on it (bend map); with `FENKRA_DEMO_PLANA=1` appears already unfolded; `FENKRA_DEMO_CHAPA=canto` with `FENKRA_EDITAR=FechaCanto` shows the corner gap handle |
| `FENKRA_DEMO_CHAPA=spline` | (B03) sketched bend on a spline: the wall follows the curve; with `FENKRA_DEMO_PLANA=1`, the flat pattern with the curved bend line and the label |
| `FENKRA_DEMO_CHAPA=linhas` / `linha_nova` | (B243, B249) sketched bend, joggle and louver with a fixed name; `FENKRA_EDITAR=DobraLinha`, `Joggle` or `Veneziana` opens the command with the line, the halves and the handles; `linha_nova` brings the bend without a line, at the fixed face step |
| `FENKRA_DEMO_CHAPA=alivios` | (B582) tapering web with serial lightening holes; `FENKRA_EDITAR=Alivios` opens the panel and `FENKRA_DEMO_PLANA=1` flattens |
| `FENKRA_DEMO_CHAPA=planificada` | (B86) the example part with a louver, in carbon steel, flattened, with the sheet metal window open and the flat pattern check already done (blank, area, mass, bends) |
| `FENKRA_DEMO_CHAPA=funil` | (B35) flange between profiles (`FENKRA_EDITAR=Funil`); with `FENKRA_DEMO_PLANA=1`, flattened |
| `FENKRA_DEMO_CHAPA=animada` | (B304) sheet metal window with the folding control at `FENKRA_DEMO_DOBRA_PCT` (50 if missing) and the bend order glyphs; `FENKRA_DEMO_ORDEM=repetida` sets both bends to 1 |
| `FENKRA_DEMO_FAB=nesting` / `dobra` / `dobra3d` / `inviavel` | sheet metal fabrication window: nesting, suggested sequence, (B167) the same with the last bend on the machine in 3D, or (B173) the glyph order with a die that is too wide, with the infeasible bend marked in 3D |
| `FENKRA_DEMO_PREVIA=<nome>` | opens a command as new, to see the ghost preview: `ultimo` (last command of the example part), `extrusao_sem_perfil` (B459: new extrude with no profile, which only asks for the profile), `membro` (with `FENKRA_DEMO_EST`), `casca`, `espessura`, `rosca`, `nervura`, `plano`; from the Solids workbench: `padrao_pontos`, `padrao_circular` and `padrao_curva` (clickable points, arrows and arc), `revolucao_ate` (the revolution stops at the block wall), `edicao_substituir` (the block top becomes a cap), `parametro_medido` (a pin with twice the measured block height), `espelho` (mirror plane), `furo_guia` (the guide lands at the center of the top face), `filete_tangente` (highlighted tangent chain), `filete_grande` (radius that does not fit: error next to the arrow and attempted surface), `escareado_casca` (shell opening the countersink), `dois_lados`, `saida`, `primitiva_base`, `mover_corpo`, `escala_corpo` (3D handles), `varredura_cantos` (B350: hollow tube on a guide with corners, the section turns at each corner; with `FENKRA_DEMO_CONCLUIR=1` shows the solid); the surface commands have `sup_dividir`, `sup_aparar`, `sup_filete`, `sup_paralela`, `sup_tangente`, `sup_intersecao`, `sup_curva_combinada`, `sup_varredura`, `sup_engrossar`, `sup_corpo`, `sup_regioes`, `sup_regioes_manter`, `sup_conectores`, `sup_concordancia`, `sup_conectar`, `op_curar` (B535: flat strips rebuilt as one smooth face), `sup_spline` (with `FENKRA_DEMO_SPLINE=1`, also picks the second point and turns on the curvature comb) |
| `FENKRA_DEMO_PREVIA=<nome>` | opens a command as new, to see the ghost preview: `ultimo` (last command of the example part), `membro` (with `FENKRA_DEMO_EST`), `casca`, `espessura`, `rosca`, `nervura`, `plano`; the surface commands have `sup_dividir`, `sup_aparar`, `sup_filete`, `sup_paralela`, `sup_tangente`, `sup_intersecao`, `sup_curva_combinada`, `sup_varredura`, `sup_engrossar`, `sup_corpo`, `sup_regioes`, `sup_regioes_manter`, `sup_conectores`, `sup_concordancia`, `sup_conectar`, `op_curar` (B535: flat strips rebuilt as one smooth face), `sup_spline` (with `FENKRA_DEMO_SPLINE=1`, also picks the second point and turns on the curvature comb) |
| `FENKRA_DEMO_FERRAMENTAL=dobradeira` / `puncao` / `matriz` / `tocha` / `soquete` / `chave` | (B171) Machines and tools window open on the category |
| `FENKRA_DEMO_PREVIA=sup_*` (fill and handles) | `sup_preencher` (G1 around a hole in a sphere; with `FENKRA_EXIBIR=zebra` shows the join), `sup_preencher_g0`, `sup_preencher_aberto` (balls at the ends and gap label), `sup_offset`, `sup_offset_neg`, `sup_offset_dois`, `sup_offset_curva`, `sup_extrusao`, `sup_revolucao`, `sup_cilindro`, `sup_tubo`, `sup_extrapolar`, `sup_ponto`, `sup_loft_solido` |
| `FENKRA_DEMO_ASM=biblioteca` / `biblioteca_inserido` / `biblioteca_ponto` / `biblioteca_solto` | Standards library panel open with M6 chosen (B374); `biblioteca_inserido` already brings one item in each mode (in hole, at point and free); `biblioteca_ponto` and `biblioteca_solto` arm the mode with the cursor stopped, to see the ghost. `biblioteca_rolamento` (B396) opens the 6010 bearing sheet and drops the 6010 and 6005 free in the assembly. `biblioteca_furo_perdido` (B461) puts the M6 in the first hole of the base plate, removes the holes from the part and leaves the screw's concentric selected, marked as lost, with Re-anchor in the panel. `FENKRA_DEMO_ASM=preencher` (B248) opens Fill holes with the ghost and label of each candidate stack. `FENKRA_DEMO_ASM=biblioteca_ficha_<id>` (B51, B398) opens the family sheet at the middle size and drops that item free; `biblioteca_b51` drops side by side the new B51 families (countersunk, pan, shoulder, stud, flange nut, toothed and wedge washers, inch Allen). `biblioteca_b44` (B44, B45) opens the ISO 15552 cylinder sheet and drops side by side the cylinder and the bearings of series 68, 69, 160, 72, NU2 and 302. `biblioteca_b46` (B46) opens the HGR linear guide rail sheet and drops the HGR25R free. `biblioteca_b43` (B43) opens the AN470 rivet sheet and drops side by side the AN470 and AN426 rivets, the AN310, AN315 and MS21042 nuts and the AN bolt. `biblioteca_b45` (B45) opens the ISO 6432 mini cylinder sheet and drops the ISO 6432 Ø16 and the ISO 15552 Ø100 (the middle size of each series). `biblioteca_b46b` (B46) opens the HGH carriage sheet and drops the carriage, rail, nut and ball screw of the middle of each series. `FENKRA_DEMO_ASM=preencher_polegada` opens Fill holes with the ASME B18.3 Allen; `preencher_sem_tamanho`, with the ISO 7379 shoulder screw, leaves the clearance holes without a size, in amber with the reason. `FENKRA_DEMO_BUSCA=<texto>` (B241) pre-writes the browser search. `FENKRA_DEMO_ASM=transmissao` with `FENKRA_DEMO_TRANS=corrente_219` (B395) opens the kart transmission: 219 chain, 11-tooth pinion and 82-tooth sprocket, with the provisional width warning. With `FENKRA_DEMO_PAINEL=rolar:x,y,dy` the panel scrolls as with the wheel |
| `FENKRA_DEMO_ASM=biblioteca` / `biblioteca_inserido` / `biblioteca_ponto` / `biblioteca_solto` | Standards library panel open with M6 chosen (B374); `biblioteca_inserido` already brings one item in each mode (in hole, at point and free); `biblioteca_ponto` and `biblioteca_solto` arm the mode with the cursor stopped, to see the ghost. `biblioteca_rolamento` (B396) opens the 6010 bearing sheet and drops the 6010 and 6005 free in the assembly. `FENKRA_DEMO_ASM=preencher` (B248) opens Fill holes with the ghost and label of each candidate stack. With `FENKRA_DEMO_PAINEL=rolar:x,y,dy` the panel scrolls as with the wheel |
| `FENKRA_DEMO_INTERF=<nomes>` | (B388) with an assembly opened by `FENKRA_ABRIR=<.fka>`, opens the interference panel when the view settles, analyzes with the subassemblies opened into parts and picks the first item whose title has all the comma-separated names (`EX-01,RD-02`); `1` only opens the list |
| `FENKRA_DEMO_ASM=engrenagens_verificar` / `engrenagens_rebaixo` | (B52) Gears window on the Verify tab of the 20×40 pair with 3 kW and allowable contact stress of 1100 MPa; or on the Design tab with the 10-tooth pinion without correction, to see the minimum x highlighted and the Use minimum button |
| `FENKRA_DEMO_ASM=fileira` / `fileira_simples` / `fileira_pino` / `fileira_parafuso` / `fileira_pronta` / `fileira_500` / `fileira_fim` / `fileira_estacoes` | (B621) curved panel with two staggered rows of flush rivets and the command open; `fileira` has one skipped and one swapped; `_pino` and `_parafuso` change the type; `_pronta` finishes and drills; `_500` finishes with 500 rivets, without drilling; `_fim` scrolls the panel to the end; `_estacoes` puts two ribs as stations, with the tool check on and four points flagged. `fixadores_fileira` and `fixadores_fileira_parafuso` open the Fastener wizard on a finished row, the second with a length that is deliberately too short |
| `FENKRA_DEMO_ASM=tangente` / `largura` / `espelho` / `espelho_pronto` | (B615) roller on the plate and tab in the slot, with the constraint command open and the ghost in place; bracket without symmetry in the Mirror component panel, which proposes the opposite part; `_pronto` has already accepted |
| `FENKRA_DEMO_ASM=reusar` / `reusar_pronto` / `sob_pedido` / `rapida` | (B497) screw in one hole of four with Reuse pattern open, or already mounted in all four; offset screw with two pending constraints in the tree; quick constraint open, waiting for the first click |
| `FENKRA_DEMO_ASM=varrido` / `varrido_envelope` | (B122) plate that turns 90° around a hole and passes 4.31 mm from a fixed plate: panel with the chart and the mechanism at the critical point, or with the envelope already created |
| `FENKRA_DEMO_DWG=explosao` | (B498) stack of four plates on the sheet: assembled on the left, exploded only in the view on the right, with balloons in tree order, parts list and the view panel open |
| `FENKRA_DEMO_ASM=explosao_muda` | the part moves 60 mm after the explosion was applied: the lines must follow |
| `FENKRA_DEMO_ASM=limites_trajeto` | point on curve with the range drawn over the trajectory itself |
| `FENKRA_DEMO_ASM=encaixe_restricao` | snap points in the constraint command, with the 90° turn requested |
| `FENKRA_DEMO_ASM=geometria` | assembly plane in the tree group and the contact attached to it |
| `FENKRA_DEMO_ASM=cadeia` / `caixa_solta` | two chained pairs, or the loose-case differential, with the simulation window open |
| `FENKRA_DEMO_ASM=transmissao` with `FENKRA_DEMO_TRANS=caixa_solta` or `FENKRA_DEMO_TRANS_MEDIDA=1` | transmission command on the loose differential, or with the two distance points already clicked in 3D |
| `FENKRA_DEMO_ASM=transmissao` with `FENKRA_DEMO_TRANS=corrente_usinada` | (B342, B345) ANSI 40 chain, 15-tooth pinion and 45-tooth sprocket, with keyway and set screw on the pinion and lightening holes and keyway on the sprocket, in the preview and in the machining panel |
| `FENKRA_DEMO_ASM=calculo_rolamento` / `calculo_engrenagem` / `calculo_estriado` / `calculo_inserido` | (B110, B111) Design calculation panel on the bearing (with example C and C0, not built in), gear or spline tab; `calculo_inserido` inserts the spring and the shaft and hub of the fit into the assembly and opens the Spring tab |
| `FENKRA_DEMO_JANELA=diagnostico` with `FENKRA_DEMO_DIAG=reordenar\|substituir\|isolar\|pais` | part with the failures of the Diagnostics panel; the variable does what the button would do, to see the result |
| `FENKRA_DEMO_ASM=resolver` | Resolve references window with one component having two candidates and one missing file |
| `FENKRA_DEMO_IMPORTAR=<arquivo>` | opens the import panel with the file, without the picker; `fenkra-conv` must be next to the executable; with `FENKRA_DEMO_IMPORTAR_OK=1`, confirms by itself and shows the report |
| `FENKRA_DEMO_SKETCH=<caso>` | opens a ready sketch with the state only the mouse would produce: `retangulo`, `canto` (command panel), `setas`, `pegas`, `barra`, `conflito`, `sombra`, `regiao` (square inside a rectangle, neighbor and open chain), `oculto`, `fatia`, `poligono`, `chanfro`, `copia`, `aparar`, `estender`, `aparar_shift`, `janela`, `cruzada`, `cadeia`, `cadeia_offset`, `snap`, `arraste`, `arraste_ctrl`, `inferencia`, `perpendicular`, `cota_raio`, `cota_diametro`, `cota_angulo`, `cota_suplemento`, `vinculo_tipo`, `vinculo_pontos`, `vinculo_quebrado`, `origem` (Origin and axes panel, origin at the center of the side face and H along Y), `origem_escolha` (picking the face center, with the origin preview), `padrao6`, `padrao8` and `padrao_linear` (B613: copies with the quantity tag), `elipse` (dimensioned axes), `cota_sobra` (B617: card for the dimension that does not fit), `dominios` (B578: closed sketch, with the subtree and an extrusion of just the domain) |
| `FENKRA_DEMO_PREVIA=rosca_furo\|rosca_furo_modelada\|rosca_interna` and `FENKRA_DEMO_CONCLUIR=1` | thread in a hole (B351): block with cosmetic thread holes (countersink on the right, through hole on the left) and the command open on a modeled thread hole (lines only while editing); `rosca_interna` opens the Thread command on the face of a countersunk hole; `rosca_m16` (B373) shows an already threaded M16x2 hole, with entry chamfer and start at 120°, and opens a second identical hole in the panel; `rosca_m16_aberto` opens only the panel of the M16x2 hole; `FENKRA_DEMO_CONCLUIR=1` finishes the command right after opening and shows the real groove |
| `FENKRA_DEMO_PREVIA=molde` | (B129) pot with inclined walls with the Mold command open and the halves 90 mm apart |
| `FENKRA_DEMO_PREVIA=boss\|snap\|grelha\|lip\|ranhura` | plastic features (B148): injection box with the ABS plastic rule and the feature open as new (tall boss with ribs and insert, two snap fits with the strain reading, crossed grille on the wall, lip and groove on the rim) |
| `FENKRA_DEMO_PREVIA=passo_<mm>` and `FENKRA_DEMO_PASSO=1` | box with that side and the extrude open; the arrow shows the drag jump in mm and in pixels |
| `FENKRA_DEMO_PREVIA=plano_<mm>` and `FENKRA_DEMO_INVERTER=1` | (B228) cube with that side and the plane offset by 0.4 side open: translucent rectangle, arrow, label and reverse button; with `FENKRA_DEMO_INVERTER=1` the button is pressed once |
| `FENKRA_DEMO_PREVIA=ponto_xyz` | (B228) point by coordinates open: three arrows, three planes and the position sphere in the middle |
| `FENKRA_DEMO_AJUDAR=<message>` | (B677) opens the "Help fix this" window with that failure message |
| `FENKRA_DEMO_JANELA_NATIVA=<painel>` | (B366) opens the panel (`comando`, `curso`...) in its own native window, on the right, covering less than half of the main one (the `FENKRA_DEMO_FOTO` capture only takes the main one; the native one is captured with the system window capture) |
| `FENKRA_DEMO_CURSO=tutoriais` | (B376) course panel on the Tutorials tab; `aula:tut_flange` opens a tutorial |
| `FENKRA_DEMO_SKETCH_CURSOR=x,y` | with `FENKRA_DEMO_SKETCH`, puts the cursor at these sketch plane coordinates |
| `FENKRA_DEMO_SKETCH_GESTO=<passos>` | with `FENKRA_DEMO_SKETCH`, sends raw pointer events to the app, through the real mouse path: `clique:x,y`, `shift:x,y`, `ctrl:x,y` and `arrasto:x0,y0,x1,y1`, separated by `;`, in sketch plane coordinates. Starts 5 s after opening; the selection after each step goes to standard error |
| `FENKRA_DEMO_PAINEL=<passos>` | sends raw pointer events, in window points, to operate the panels as the mouse would (B358): `clique:x,y`, `arrasto:x0,y0,x1,y1` (press, move and release), `segura:x0,y0,x1,y1` (keeps the button down, to capture the docking shadow or an ongoing resize) and `rolar:x,y,dy` (mouse wheel over the point; negative `dy` moves the content down) and `pairar:x,y` (moves the pointer to the button and stops there, to capture the tooltip: after 5 s stopped the animation and the step-by-step appear; `config.json` with `"dica_simples": true` shows the simple tooltip); `ctrl:x,y` and `shift:x,y` (click with the modifier, B368) and `tecla:F2` (presses and releases the key by its egui name: `F2`, `Escape`, `Enter`, `Tab`), separated by `;`. Starts 4 s after opening |
| `FENKRA_DEMO_ENCAIXE=1` | opens an oblique round tube fitted into another (B155), with the corners window and the fit card open; `=folga` also shows the floating gap label |
| `FENKRA_DEMO_LIMITE=<x\|y\|z>:<mm>[:estender]` | with `FENKRA_DEMO_EST=1`, opens the corners window with the trim/extend to limit section (B37) and the chosen plane |
| `FENKRA_DEMO_CORTE_TUBO=<0..1>` | (B163) opens the tube cutting path window with the head at that position; use with `FENKRA_DEMO_ENCAIXE=1` |
| `FENKRA_DEMO_PORTICO=<n\|v\|m\|d\|s>` | (B114/B115, B631) `s` opens a column with three welds, one failing, and their verification; the others open an example frame (two fixed columns and a beam, load on the beam, force at the top and self-weight) with the analysis window and the N, V, M diagram or the deformed shape in 3D |
| `FENKRA_DEMO_REFORCO=<triangular\|chanfrado\|poligonal>` | square tube L with end plate and stiffener at the meeting edge (B255); with `FENKRA_EDITAR=Reforço1` or `Placa1` opens the panel |
| `FENKRA_DEMO_QUADRO=1` | tube frame with bent rails and cross members fitted in the middle of a run and at a bend node, with the cut list open (B387, K-09) |
| `FENKRA_DEMO_GOMOS=1` | round tube L with simple cut in four segments (B326); with `FENKRA_EDITAR=Membro` opens the node panel |
| `FENKRA_DEMO_SOLDA=<cosmetico\|solido\|intermitente>` | tube against plate with the fillet bead (B285) |
| `FENKRA_DEMO_ESTADO=<nome>` | forces the state in the bar: `sem`, `liberada`, `editado`, `leitura` or `conflito` |
| `FENKRA_DEMO_PROJETO=1` | opens an example project with the panel in view; `comparar` already shows the comparison with the revision; `versoes` (B214) opens the Compare versions v1 ↔ v2 window, with the state and metadata of each version |
| `FENKRA_DEMO_PROJETO=liberacao` | (B141) project with one approved change request with an issued notice, another one open, and the Changes and release window; `FENKRA_DEMO_LIBERACAO_ABA=1` shows the tab of the package already generated by notice ECN-0001 |
| `FENKRA_DEMO_PROJETO=fabrica` | (B612) project with a frame and two sheets released and the window on the Shop package tab; `FENKRA_DEMO_FABRICA=faltas` shows the missing data warning |
| `FENKRA_DEMO_PROJETO=arvore` | (B364) kart project with subassemblies, released and in-work parts, the Product tree window open and the thumbnails generated; `FENKRA_DEMO_ARVORE_CARTAO=<PN>` shows that node's card as if the mouse were over it and `FENKRA_DEMO_ARVORE_FOCO=<nome>` enters the assembly |
| `FENKRA_DEMO_SECAO=1` | turns on the section cut in the shell preview |
| `FENKRA_DEMO_ARQUIVO=<caminho>` | opens this `.fkp`, `.fka` or `.fkd` on startup |
| `FENKRA_DEMO_APARENCIA=preto\|branco\|<RRGGBB>` | paints the open part with this color (B425), to check its contrast with the background; combine with `FENKRA_DEMO_TEMA` |
| `FENKRA_DEMO_APRESENTACAO=1` | hides the origin (planes and axes) of the open part, for a clean capture (B430) |
| `FENKRA_DEMO_CUSTOS=1` / `modelo` | (B118) opens the Costs panel with the example prices and lot 10, without reading the person's model; `modelo` already shows the prices. Works on the part and, with `FENKRA_DEMO_ASM=custos`, on a table with a subassembly, a purchased item without price and the structured parts list |
| `FENKRA_DEMO_SEQUENCIA=1` with `FENKRA_DEMO_ASM=instrucoes` | (B168) Path and tightening section open at the pin step, already checking |
| `FENKRA_DEMO_TOCHA=1` with the weld bead demo | (B174, B167) bead panel with the torch test on and a neighbor tube in the way |
| `FENKRA_DEMO_ASM=instrucoes` / `instrucoes_aviso` / `instrucoes_vazio` | (B124) box with pins and lid in three steps, at the second; `_aviso` removes the lid and adds a part with no step; `_vazio` starts with no steps |
| `FENKRA_DEMO_SIMULACAO=<vazio\|condicoes\|resultado\|deslocamento\|seguranca\|velho\|validacao\|sondas\|modos\|calor\|flambagem\|fadiga\|topologia\|calculix>` | (B159) opens the Simulation workbench with the example bracket: no study, with the force open for editing, with the result of each map, with the result out of date after a change to the part, or with the known-answer cases running (`validacao`, B195), or with two probe points and the chart between them (`sondas`, B193), or with vibration or heat computed (`modos` and `calor`, B194). `flambagem`, `fadiga` (with an S-N curve only for the image), `topologia` and `calculix` open the extra analysis after the result and start the computation (B160, B133, B132) |
| `FENKRA_DEMO_ESCOAMENTO=<vazio\|condicoes\|resultado\|pressao\|corte\|fora\|limite\|dominio>` | (B603) opens the flow study with the example nozzle; `dominio` computes and opens the goals and fluid domain sections (B196, B161) |
| `FENKRA_DEMO_REVERSA=<vazio\|nuvem\|alinhar\|regioes\|cilindro\|secao\|mapa>` | (B158) opens Reverse engineering with an example measured part: no mesh, with the point cloud, with three point pairs, with the regions separated, with the cylinder chosen, with the cut at z = 22 or with the cylinder deviation map |
| `FENKRA_DEMO_REVERSA=livre` | (B175) the same screen with a bump and the NURBS surface already fitted |
| `FENKRA_DEMO_COMPOSITOS=<vazio\|molde\|camada\|todas\|corte\|cisalhamento\|solido>` | (B622) opens the Composites workbench with the example curved panel: no laminate, at the mold step, with the reinforcement chosen, with the plies separated, sectioned or with the solid generated; `cisalhamento` uses a double curvature panel. `FENKRA_DEMO_COMPOSITOS_PASSO=<3 a 5>` scrolls the panel to the step |
| `FENKRA_DEMO_ERGONOMIA=<vazio\|corpo\|postura\|alcance\|longe\|conforto\|avaliacao\|animacao>` | (B152, B178, B208, B209) opens the Ergonomics workbench with the example workstation: no manikin, at each panel step, with the hand pinned at an out-of-reach point, bent over with the color map or in the middle of the sequence |
| `FENKRA_DEMO_PESSOA=<pasta\|tocar>` | (B676) with `FENKRA_DEMO_ARQUIVO=<assembly.fka>`, opens the Ergonomics workbench on the first manikin with a sequence and writes `quadro_NNNN.png` to the folder, 24 per second of animation, with `pronto.txt` at the end; `tocar` only plays it. The angle comes from `FENKRA_DEMO_CAMERA` |
| `FENKRA_DEMO_VERIFICAR=1` | opens the Check requirements panel with one requirement of each type (if the part declares none) and checks right away (B418) |
| `FENKRA_SEM_CACHE_FORMA=1` | turns off the on-disk cache of the freeform conversion, to measure or capture progress (B426); `FENKRA_CACHE_FORMA=<pasta>` changes the cache folder |
| `FENKRA_DEMO_PARAM=1` | in the open assembly, opens the assembly parameters with the first value published by a part already linked (B409): locked row with the source and the Release button |
| `FENKRA_DEMO_FLEX=1` | in the assembly, opens the panel of the first subassembly, with its mechanism (B422); `FENKRA_DEMO_FLEX=<nome>,<valor>` opens the subassembly whose name contains `<nome>` and sets its first joint to the value (degrees or mm), as the panel field would |
| `FENKRA_DEMO_CAM=<modo>` | opens the Machining workbench with the example plate (B308): `preparo`, `operacoes`, `vazio`, `simular` (in the middle of the cut), `erro` (stopped at the tool holder collision), `comparar`, `gcode`, `laser`; `superficie` with the ball-end finishing bump (B588); with the example lathe shaft (B587): `torno`, `torno_vazio`, `torno_operacoes`, `torno_simular`, `torno_gcode` |
| `FENKRA_ABRIR=<nome ou arquivo>`, `FENKRA_BANCADA=sup` | with a name, opens the command or annotation with that name in the open part; with the path of a `.fkp`, `.fka` or `.fkd`, opens the file (B390). `FENKRA_BANCADA=sup` opens the Surfaces workbench |
| `FENKRA_EN=1` | interface in English |

## Release

1. Bump the version on line 14 of `Cargo.toml` (`0.1.0-alpha.N`).
2. Commit and tag `v0.1.0-alpha.N`.
3. Close the app and run `powershell -ExecutionPolicy Bypass -File scripts\release.ps1`
   → `dist\Fenkra-<version>-windows-x64\` and the `.zip`.
4. Commit the updated `Cargo.lock`.

## Git versioning

- Working branch: `develop` (remote `origin` = `github.com/JvDNasci/fenkra`); `main` receives the releases.
- One commit per backlog item, message in Portuguese, quoting the ID (`DR-20`, `BM-SKT-03`…).
- New icons: generate with `scripts/gerar_icones.py` in a temporary folder and copy **only the new names**.
- New interface text always comes with its translation in `crates/fenkra-app/src/i18n.rs`.

Command with no case in the recorder: `python -I scripts/media/fotos.py --exe <fenkra.exe> --trabalho <pasta>` builds the GIF
from real captures of the states listed in `docs/media/fotos.json` (`externo` script).

## CI and licenses

`.github/workflows/ci.yml` runs on every commit and publishes nothing. Without OpenCASCADE: clippy and tests. With OpenCASCADE: tests and corpus. Licenses: `cargo deny check licenses bans sources` and the cargo-about list.

Every source file starts with the SPDX header. Apply it with `python scripts/spdx.py` and check with `python scripts/spdx.py --verificar`; the test `crates/fenkra-app/tests/spdx.rs` rejects files without the header.
