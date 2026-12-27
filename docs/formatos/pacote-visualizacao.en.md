# Visualization package `.fkv` (version 1)

[Português](pacote-visualizacao.md) · **English**

The browser does not run the kernel, so Fenkra's native file does not open on the web by itself. The `.fkv`
(Fenkra Visualização) is the read-only file that Fenkra generates from a part, assembly or drawing, and that the web
viewer opens with nothing to install. It is an open format, read-only, without exact design geometry: it does not go back
into the CAD.

Who generates it: `fenkra-pacote` (menu File > Export visualization, or `fenkra-cli visualizar`). Who reads it: the page
`crates/fenkra-pacote/web/visualizador.html` and the reference reader in Rust (`Pacote::ler` and `Pacote::validar`).

## Container

Plain ZIP (methods 0 and 8, no encryption, no ZIP64). The names are fixed:

| File | Content |
|---|---|
| `pacote.json` | manifest (below); always first |
| `cena.glb` | binary glTF 2.0 with the meshes and hierarchy; absent for a drawing |
| `folhas/f<N>.json` | one drawing sheet in vector form, one per sheet |

Generation is a function of the document: the same document gives the same file, byte for byte.

## Version

`formato` is `fenkra-visualizacao` and `versao` is an integer. A new field does not change the version; changing or
removing a field does. A version N reader refuses a package with a higher version and states why; it ignores fields it
does not know. This is version 1.

## Scene (`cena.glb`)

Valid glTF 2.0 in any reader, with the required `KHR_mesh_quantization` extension (8-bit normals, 16-bit indices when
they fit). Positions are in **millimeters, with Z up**, as in the model. So that the file stays correct in generic
readers, the node `fkv:raiz` (marked with `extras.fkv_raiz`) holds the matrix that converts to meters and rotates Z to
Y. Fenkra's viewer ignores this root.

- Each node has `extras.fkv` with the **stable ID**: the same text as the `id` field of the manifest tree.
- Each mesh has `extras.fkv` with the mesh id (`m<N>`), which appears in `malhas` in the manifest.
- A part used in several places is a single mesh, with one node per occurrence (the mesh is stored once).
- The matrices of part nodes are already world matrices (group nodes have identity).
- With `decimado` in the manifest, the mesh comes without normals and the reader computes them.

### Compressed scene (`EXT_meshopt_compression`, optional)

With the compression option (`Opcoes::compactar`, `fenkra-cli visualizar --compactar`, or the size budget), each GLB
view goes through the open extension `EXT_meshopt_compression` (ADR 0102):

- positions and normals in `ATTRIBUTES` mode (version 0, no filter), indices in `INDICES` mode (version 1);
- the GLB binary (buffer 0) holds only the streams; buffer 1 is a fallback without data, with
  `extensions.EXT_meshopt_compression.fallback = true`, and gives the uncompressed size;
- the extension goes into `extensionsUsed` and `extensionsRequired`. A glTF reader without support refuses the scene,
  which is why it is not the default. Fenkra's viewer and the Rust reader (`fenkra_pacote::meshopt::descompactar`)
  decode and get exactly the bytes that would be in the GLB without compression.

The manifest does not change with compression.

## Manifest (`pacote.json`)

Top-level fields:

| Field | Type | Meaning |
|---|---|---|
| `formato`, `versao` | text, integer | identification |
| `gerador` | text | program and version that generated it |
| `tipo` | `peca`, `montagem`, `desenho` | what the package shows |
| `nome`, `unidade` (`mm`), `eixo_para_cima` (`Z`) | text | |
| `cena` | text or null | GLB path |
| `atributos` | object | of the part, assembly or drawing (below) |
| `arvore` | list | nodes, in depth-first order |
| `malhas` | list | one per body, in the order of the GLB meshes |
| `pmi` | list | 3D and MBD annotations, with targets |
| `capturas` | list | annotation view captures |
| `vistas` | list | saved cameras |
| `estados` | list | assembly display states |
| `passos` | list | assembly explosions, step by step, already computed (below) |
| `instrucoes` | object | assembly instruction steps (below); only when the assembly has steps |
| `baloes` | list | one balloon per list item, in the assembled state (below) |
| `analise` | object | already computed assembly interferences and clearances (below); only for `montagem` |
| `lista` | list | assembly parts list (item, quantity, name, file) |
| `folhas` | list | drawing sheets (id, name, file, width, height, format) |
| `tabelas` | list | text of the drawing tables (header and rows) |
| `estatisticas` | object | unique parts, instances, triangles |
| `decimado` | number or null | fraction of triangles kept, if decimated |
| `avisos` | list of text | what the generator could not carry |

### `arvore`

Each entry: `id` (stable), `pai` (id or null), `nome`, `tipo` (`peca`, `corpo`, `grupo`, `montagem`), `no` (node index
in the GLB), `malha` (mesh id or null), `visivel`, `cor` (RGB, when present), `atributos`. In an assembly, each `peca`
also carries `arquivo`: the same key as in `lista` (path relative to the top assembly, with `#configuração` when
present), to match part, item and balloon.

**Stable IDs.** They come from the document IDs: `n<id>` for an assembly component, `c<id>` for a body (collector)
inside a part, with the part ID in front (`n3/c1`). Inside a subassembly, the prefix is the ID of the subassembly
component (`n7/n2`). The same document always generates the same IDs, and so do those of PMI (`p<id>`) and captures
(`k<id>`).

### Part `atributos`

`nome`, `pn`, `descricao`, `material`, `tipo_de_peca`, `massa_kg`, `volume_mm3`, `area_mm2`, `caixa_mm` (minimum and
maximum), `dimensoes_mm`, `centro_de_massa_mm`, `personalizados`. Mass uses the material density of each body.

### `malhas`

`id`, `nome`, `triangulos`, `vertices`; and, without decimation, `faces` (start of each face, in indices) and
`tipos_de_face` (type 0 plane, 1 cylinder, 2 cone, 3 sphere, 4 torus, 5 free, and the area). With the capture option on
(default without decimation), `capturas`:

- `pontos`: `[x, y, z, tipo]` in mm and double precision, in the part's reference; type 0 vertex, 1 midpoint,
  2 circle center;
- `circulos`: `[cx, cy, cz, radius, nx, ny, nz]`.

They come from the formula of each B-rep edge, not from the mesh. So the measurement between two of them in the viewer is
the CAD's, without a kernel (1e-9 mm rounding in the file).

### `pmi`

`id`, `nome`, `tipo`, `dimensional`, `texto` (already with prefix and tolerance), `valor` (measured, when present),
`ancoras`, text `deslocamento`, `alvos` (one per anchor, or null; each with `classe`, `ponto`, `direcao`, `raio`,
`furo`), `no`, `visivel`, `pasta`. Tolerance frames, datums, roughness and welds carry the ready text in `texto`.

Notes and feature callouts carry `setas`, one per anchor: `ancora`, `lado` (0 automatic, 1 left, 2 right, 3 top,
4 bottom of the text box), `ponta` (`cheia`, `aberta`, `ponto`, `barra`, `nenhuma`) and `vias` (intermediate vertices).
Welds with a measurement carry `cordao`: `perna_mm`, `visivel` (author's choice) and `segmentos` (pairs of points of the
marked edge). The bead is display only: none of this changes mass, volume or the list. Additive fields, format still at
version 1 (ADR 0075).

### `analise` (assembly)

Computed by Fenkra at generation time, because the browser has no kernel. Fields: `calculada` (`false` with `motivo` when
it was not possible: no kernel or more than 150 top-level components), `tolerancia_mm3`, `limite_folga_mm`,
`interferencias` and `folgas`.

- Interference: `a` and `b` (tree ids), `nome_a`, `nome_b` and `volume_mm3` of the common solid.
- Clearance: `a`, `b`, `nome_a`, `nome_b`, `distancia_mm` and `metodo`. Applies between parts that do not interfere and
  are less than `limite_folga_mm` apart. The `vertices` method measures a sample of vertices of each part against the
  solid of the other: it is an upper bound of the real clearance, exact between planar faces and cylinders.

Only top-level components enter (id `n<id>`); a subassembly counts as one part.

### `capturas`, `vistas`, `estados`

- Camera: `alvo`, `yaw`, `pitch` (radians), `distancia`, `ortografica`. The camera looks at the target from
  `alvo + distancia * (cos(pitch) cos(yaw), cos(pitch) sin(yaw), sin(pitch))`, with Z up.
- Capture: `id`, `nome`, `camera`, `pmi` (visible ids), `ocultos` (numeric document IDs, which the reader matches with
  `n<id>` or `c<id>`), `com_modelo`. Captures come in creation order and the viewer shows them in sequence (Capture 1, 2,
  3…), as detailing stages, with previous and next.
- State: `nome`, `ocultos` (tree ids), `cores`, `deslocamentos` (explosion, mm in the world), `camera`.

### `passos` and `baloes` (assembly)

Computed by Fenkra: the page does not recompute the explosion, it only applies it. Each explosion: `nome`, `passos` and
`linhas` (`id` and `pontos` of the explosion line of each component, from the assembled position onward).

Each step: `indice` (position in the explosion, counting suppressed ones), `nome`, `modo`, `distancia_mm`, `movidas`
(tree ids), `deslocamentos` (`id` and `d`: the accumulated amount up to this step, in world mm, of each component that
has already moved), `seta` (`ponto` and `direcao`), `lista` (parts moved in this step: `item`, `quantidade`, `nome`,
`arquivo`) and `baloes`.

A component's offset carries its children: in the scene, apply `d` as a translation on the component node, on top of the
base matrix. The position of a part is the assembled one plus the sum of its `d` and those of its ancestors.

Balloon: `item` (the number in `lista`), `id` (the tree part, first occurrence of the item), `arquivo` and `ponto` (part
center, already with the step offset). In the top-level `baloes`, the assembly is assembled. The step list and balloons
come from the parts that moved: nothing is typed.

### `instrucoes`

`titulo` and `passos`. Each step: `nome`, `texto`, `novas` (components that enter in this step), `antes` (already
mounted), `ocultas` (not shown yet), `deslocamentos` (`id` and `d`, only of the new ones, from the step explosion),
`camera` (or null), `lista` and `baloes`, as in `passos`. The page shows the new ones highlighted.

### File paths

The package does not carry the machine path. In `arquivo`, a relative path stays as is and an absolute one becomes
`fora-<8 digits>/<name>`, where the code comes from the folder. In `avisos`, only the file name remains.

## Sheets (`folhas/f<N>.json`)

Native vector, in paper millimeters, with Y up and the origin at the bottom left corner. It is neither PDF nor image.
Fields: `id`, `nome`, `largura`, `altura`, `formato`, `vistas` (id, nome, `escala`, `caixa`, `origem`) and `itens`. Each
item has `t`:

| `t` | Fields |
|---|---|
| `l` line | `p` (x, y, x, y, ...), `e` (0 visible, 1 thin, 2 hidden, 3 center, 4 thick), `w` optional width |
| `f` filled polygon | `p` |
| `x` text | `p` (baseline), `s`, `h` (height), `a` (degrees), `al` (0 left, 1 center, 2 right), `b` bold |

Optional on any item: `c` own color, `o` id of the drawing object, `er` object with a problem. Dimensions, title block
and tables already come as lines and texts.

## The viewer in PLM (B339)

The page `visualizador.html` has, besides the above, the Zones, Assembly and Compare tabs:

- **Zones**: product region as a box ("entirely inside" or "touches" mode), volume range, material, text; list with
  summed mass and volume; isolate and highlight the result; parts by range along an axis.
- **Assembly** (only for `tipo` `montagem`): summary, interferences and clearances from `analise`, and where used (parts
  with the same code or the same mesh, with the tree path).
- **Compare**: two packages by stable IDs. Lists added, removed, moved (node matrix), changed (name, code, material,
  mass, volume, area, triangles, visibility), change in totals and interferences that appeared or disappeared. It paints
  what differs in the open package and switches sides.

Extra inputs of the page: an embedded second package (`pagina_html_completa`), `?cmp=URL` together with `?src=`, and
`postMessage({fkv, comparar, meta})`. `meta` is optional and carries `estado`, `revisao`, `versao`, `pn` and
`comparando`; it appears next to the title. It does not go in the package because the state changes later.

### Project assemblies and product tree (B339, B364, ADR 0096)

A part in the index has one package per version (`.visualizacao/<id>-<hash>.fkv`). An assembly and a file outside the
index have one package per **signature**: `.visualizacao/arquivos/<nome>-<assinatura>.fkv`, where the signature combines
the file content and the signatures of its children. If a lower part changes, the signature changes; the 6 newest
packages of each file are kept. From the product tree, "View in browser" opens the node's package (generated if missing)
and "Compare with previous" also opens the earlier package (for a part, that of the previous version; for an assembly,
that of the previous signature), with the page's Compare tab. The thumbnail of each tree node comes from the same package
(`fenkra_pacote::miniatura`).

## Augmented reality (B184, ADR 0144), Experimental

This is not a `.fkv`: it is a folder to publish, with `index.html`, `modelo.glb` and `modelo.usdz` (one for each phone
system), in meters and Y up. The page recognizes the device, shows a single button ("Ver no ambiente", view in your
space) that opens its viewer and carries the QR code of the address. It needs public HTTPS; a local file does not open.
Only what is visible goes out, with no part names.

## Page for the client (B604)

A `.html` file for people who do not use CAD: cover with the sender's name and logo, three gestures explained (rotate,
zoom, move), large buttons in Portuguese and English and a gradient background. It offers Parts (highlight in 3D),
Separate, Assembly (the explosion steps in reverse, animated), See inside, Measure, Drawings, Background and, when they
exist, Instructions (step by step), Situations (display states), Numbers (balloons) and Photo (saves the view as PNG).
Warnings, analysis, annotations, captures and custom properties are not sent. The package stays the same; what changes is
the page, which receives the `cliente` key in the `fkv-meta` JSON and a security policy that forbids any network request.

In the application: Export visualization, "Page for the client". In `fenkra-cli visualizar`, the cover comes from
`.visualizacao.json` in the folder:

```json
{
  "simplificada": false,
  "cliente": {
    "remetente": "Oficina Exemplo",
    "logotipo": "logo.png",
    "titulo": "Bancada de montagem",
    "mensagem": "Segue o projeto para sua aprovação.",
    "fundo": "forja",
    "desenhos": ["bancada.fkd"]
  }
}
```

Nothing is filled in by itself. `fundo` is `forja`, `prancheta`, `ceu`, `noite`, `estudio` or two colors
`#rrggbb,#rrggbb`. The logo is PNG, JPG, SVG or WebP up to 512 KB, inside the folder.

The client output always leaves out warnings, interference analysis and part paths. With `simplificada` (or `--decimar`)
only the **outer shell** remains (`preparar` in `fenkra-pacote/src/cliente.rs`): the triangles visible from outside, one
body per color, without part tree, names, attributes, annotations, list, steps, drawings or exact points; the manifest
carries `simplificado: true` and the outer box in `atributos.dimensoes_mm`. The outer shape can still be measured on the
mesh.

## Security

The package carries no code. The viewer only reads data, escapes all text before putting it on the page and makes no
network request on its own (it only fetches the `.fkv` when given a URL).

## Conformance

The test `crates/fenkra-pacote/tests/corpus.rs` generates part, assembly and drawing packages, opens them with the
reference reader, validates the references (nodes, meshes, sheets, unique IDs, parents) and checks numbers against the
document.

`tests/conformidade.rs` (B181) opens **five reference packages** (`tests/referencia/`: part, decimated part, assembly
with steps, compressed assembly and drawing) in each reader: the Rust one (`Pacote::ler` and `validar`, which also checks
steps and balloons against the tree and list) and the page one (the part of `visualizador.html` that opens the ZIP and
GLB, run by Node through `tests/leitor_web.mjs`). Both must give the same summary, with the sum of each accessor after
decoding. The same suite generates the five again and checks the round trip (read, rewrite, same bytes) and the
measurement between hole centers to 1e-6. The stored files change only with `FENKRA_FKV_REFERENCIA=1`, when the format
changes on purpose.

## Opening the file (B365)

- **Default:** File, Export visualization writes a self-contained `.html` page. Double-click opens it in the browser,
  without internet. The plain `.fkv` is the advanced option of the same panel. After saving, the panel offers "Open in
  browser".
- **`Fenkra Visualizador.html`** goes in the release folder. Open it and drag the `.fkv` onto the screen, or tap Open and
  choose the file. It is generated by `fenkra --gerar-visualizador <saida.html>` (the template in `web/` has placeholders
  to fill, so the raw file is not copied).
- **Double-click on the `.fkv` (Windows):** Settings, Layers and profile, "Associate .fkv with Fenkra". It writes two
  keys in `HKCU\Software\Classes`, only on click, and there is "Undo the association". Double-click calls
  `fenkra --abrir-fkv "%1"`, which writes a temporary page and opens it in the browser without bringing up the program
  window (ADR 0072).

### Phone: what was tested and what works

Test done in Fenkra's built-in browser, emulating 375x812 with an Android user agent (Pixel 8), serving the folder over
`http://127.0.0.1`:

| Case | Result |
|---|---|
| `.html` page with the package inside, opened by **link** | Works: loads, shows the part in 3D, no horizontal scroll, panel at the bottom, touch buttons |
| Empty `Fenkra Visualizador.html` | Works: shows the clear instruction; choosing the `.fkv` with the file field loads the model |
| Opening the **local** file (`file://`) | **Could not be tested**: the built-in browser refuses `file://`. On a real phone this depends on the device and system |

Plainly: **the guaranteed way on a phone is to open by link.** Publish the `.html` at any address (website, cloud with a
direct link, team server) and open the link. Opening a file received by message or e-mail usually works on Android
(Chrome opens `.html` through the file manager) and is not reliable on iPhone; that is the system, not the viewer. The
command panel says the same.
