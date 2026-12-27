# Parametric exchange tree (`.fkx`), version 1

[Português](arvore.md) · **English**

An open format to carry the **recipe** of a part, not just the finished body: sketches with geometry, constraints and
dimensions, commands with parameters, names, colors and assembly structure. Fenkra reads and writes this format. Any
program or script can write it by following this page.

- **Schema (JSON Schema):** [`arvore-v1.schema.json`](../../crates/fenkra-conversor/esquema/arvore-v1.schema.json).
  Fenkra's reader validates against this same file.
- **Decision:** [ADR 0035](../arquitetura/adr/0035-esquema-aberto-de-arvore-parametrica.md) (in Portuguese).
- **Scripts for other programs:** the project does not distribute any for now. See
  [ADR 0036](../arquitetura/adr/0036-termos-das-apis-e-exportadores-por-script.md) (in Portuguese).

## General rules

- UTF-8 text in JSON. Extension `.fkx`.
- Lengths in millimeters, angles in degrees. `unidades` is always `"mm"`: whoever writes converts.
- Fields outside the schema are errors. A file the reader accepts is a file understood in full.
- Parameter and command values are **text expressions** (`"20"`, `"L*0.6"`), so they stay linked to the parameters.
  Sketch coordinates are numbers: they are the solved state, the solver's starting point.
- Ids are texts of your choice. Bodies, references and items have a unique id in the part. Points and curves have a
  unique id within their sketch.
- The optional field `fora` lists, as text, what the writer could not carry. It warns that the tree is incomplete.

## Top of the file

| Field | Required | What it is |
|---|---|---|
| `formato` | yes | Always `"fenkra-arvore"` |
| `format_version` | yes | Format version, today `1` |
| `unidades` | yes | Always `"mm"` |
| `pecas` | yes | List of parts, with at least one |
| `gerador` | no | Who wrote it |
| `montagem` | no | Assembly structure |
| `fora` | no | What was left out |

A file of a version newer than the program's is refused with a warning. Old versions go up through the program's
migration chain, the same as for other Fenkra files.

## Part

`id`, `nome`, `arvore` (required), `parametros`, `corpos`, `referencias`, `ativos`, `chapa` and `recursos`.

- **`parametros`:** `nome`, `expressao`, `grandeza` (`comprimento`, `angulo`, `numero`), `comentario` and `publicado`
  (other parts and the assembly can follow the value). The name starts with a letter or `_` and has only ASCII letters,
  numbers and `_`.
- **`corpos`:** `id`, `nome`, `cor` (`[r, g, b]`, 0 to 255). Without bodies, everything goes into one body.
- **`ativos`:** how many tree items are active, counting from the start. Absent, all.
- **`chapa`:** when present, the part is sheet metal. `espessura`, `raio` (inner bend) and `fator_k` (required);
  `planificada` (the part is computed unfolded), `material`, `metodo` (`fator_k`, `deducao` or `tolerancia`, the last
  two at 90° with the value in `compensacao`), `alivio` and `alivio_forma` (`retangular`, `redondo`, `rasgo`) as flange
  defaults, and `canto`, the default corner relief. The writer carries the already resolved values: sheet metal styles do
  not go into the file.
- **`recursos`:** the user features placed in the part. Each has `id`, `recurso` (`.fku` file), `definicao` (fingerprint
  of the definition used), `entradas`, `valores`, `escritos` and the names of what it created in `itens`, `referencias`
  and `parametros`. The items are ordinary tree items; this list only serves to rebuild them.

## User feature (`.fku`)

JSON with `formato` (`"fenkra-recurso"`), `format_version` (`1`), `nome`, `descricao` and:

| Field | What it is |
|---|---|
| `peca` | A part in this same format, with only the items, references and parameters of the feature |
| `entradas` | What each use provides: `nome`, `tipo` (`plano`, `eixo`, `esboco`, `caminho`, `arestas`, `aresta`, `faces`, `posicao`), `descricao` and `onde`, the JSON pointers inside `peca` that it fills |
| `publicados` | The parameters that whoever inserts may change: `nome`, `descricao`, `minimo`, `maximo` |

When inserted with id `r1`, the item `furo` becomes `r1_furo` and the parameter `d` becomes `r1_d`: a feature placed
several times does not mix with itself, nor with the part that receives it.

## Planes, axes and points

| Type | Accepted forms |
|---|---|
| Plane | `"XY"`, `"XZ"`, `"YZ"` or `{"referencia": id}` |
| Axis | `"X"`, `"Y"`, `"Z"`, `{"esboco": id, "curva": id}`, `{"referencia": id}`, `{"origem": xyz, "direcao": xyz}`, `{"face": xyz}`, `{"aresta": xyz}`, `{"planos": [plane, plane]}` |
| Point | `[x, y, z]`, `{"referencia": id}`, `{"esboco": id, "ponto": id}` |
| Curve | `"X"`, `"Y"`, `"Z"`, `{"referencia": id}` (reference line), `{"esboco": id, "curva": id}` or `{"pontos": [xyz, ...]}`, a fixed polyline that does not follow the model |

## References

Each has `id`, `nome` and `definicao`, with `tipo`:

| `tipo` | Fields |
|---|---|
| `plano_deslocado` | `base` (plane), `deslocamento` |
| `plano_fixo` | `origem`, `x`, `normal`. Stays put: does not follow any face |
| `plano_de_face` | `origem` (point on a planar face), `x`, `normal`. Moves with the face along its normal |
| `plano_angulo` | `base` (plane), `eixo`, `angulo` in degrees |
| `ponto` | `x`, `y`, `z` (expressions), `sistema` (plane, optional) |
| `reta` | `ponto`, `direcao` (axis), `inicio`, `fim` |
| `reta_pontos` | `a`, `b` (points); `inicio`, `fim`, extension beyond each end |

## Tree items

The order of the list is the order of the history. Each item has `id`, `nome`, `comando` and, if needed, `corpo`,
`suprimido`, `suprimir_se` (expression), `oculto` and `cor`.

`operacao` is `unir`, `cortar` or `intersectar`. `termino` is an object with `tipo`: `cego` and `simetrico`
(`distancia`), `dois_lados` (`a`, `b`), `atravessar`, `ate_plano` (`plano`), `ate_proxima`, `ate_ultima`.

| `comando.tipo` | Fields |
|---|---|
| `esboco` | see below |
| `extrusao` | `esboco`, `operacao`, `termino`; `inverter`, `saida`, `fina`, `direcao` |
| `revolucao` | `esboco`, `eixo`, `angulo`, `operacao`; `angulo2`, `simetrico`, `fina` |
| `furo` | `esboco` (its points are the centers), `forma`, `diametro`, `termino`; `inverter`, `rosca`, `ponta` |
| `filete` | `raio`, `arestas` |
| `chanfro` | `distancia`, `arestas` |
| `casca` | `faces` (a point on each open face), `espessura`; `para_fora`, `fechada` |
| `primitiva` | `forma`, `plano`, `a`, `b`, `c`, `d`, `operacao` |
| `padrao` | `forma`; `fontes` (ids; empty repeats the body), `pular` (pairs `[i, j]`) |
| `espelho` | `plano`; `fontes` |
| `transicao` | `secoes` (ids of two or more closed sketches, in order), `operacao`; `regrada` (flat faces between sections), `fechada`, `torcao` (per section, how many vertices the start point advances), `inicio` and `fim` (`condicao` `livre` or `normal`, and `intensidade` from 0 to 3) |
| `varredura` | `esboco` (closed profile), `caminho` (curve), `operacao`; `modo` (`corrigido`, `fixo`, `frenet`), `fina` (wall thickness) |
| `parede_chapa` | `esboco` (closed profile); `inverter`, `deslocamento`, `meio`. Requires `chapa` in the part |
| `aba` | `aresta` (point on a straight sheet edge), `comprimento`, `angulo`; `raio`, `recuo1`, `recuo2`, `inverter`, `alivio`, `alivio_forma`, `lado` (`dobra_fora`, `material_fora`, `material_dentro`), `meia_esquadria` |
| `bainha` | `aresta`, `comprimento`; `folga` (0 crushes), `inverter`, `forma` (`fechada`, `gota`, `enrolada`) |
| `dobra` | `a`, `b` (points of the line on the face), `angulo`; `raio`, `inverter` (the other side turns), `para_baixo`, `esboco` (each of its lines becomes a bend), `posicao` (`centro`, `inicio`, `fim`, `vertice_externo`) |
| `canto_fechado` | `em` (sheet vertex between two 90° flanges), `folga`; `encontro` (`topo`, `sobreposto`, `sob`, `aberto`), `cobertura` (0 to 1), `estreito`, `todos`, `inverter`, `alivio` (`nenhum`, `redondo`, `quadrado`, `rasgo`), `alivio_tamanho` |
| `alivio_canto` | `em`, `tamanho`; `forma` (`redondo`, `quadrado`, `gota`, `aeronautico`, `rasgo`) |
| `recorte_chapa` | `esboco`; `folga`, `inverter`, `reto` (does not follow the bends), `na_planificada` (the sketch lies on the flat pattern) |
| `membro` | `caminhos` (curves), `secao`, `cotas`; `familia`, `designacao`, `ancoragem` (0 to 9), `angulo`, `deslocamento_x`, `deslocamento_y`, `prolongamento1`, `prolongamento2`, `canto` (`nenhum`, `meia_esquadria`, `aparar`, `encaixe`), `folga`, `material`, `espelhar`, `encaixe` (`cut`, `wall`, `face`, `slot`, `ordem`) |
| `placa_extremidade` | `em` (point on the member's end face), `espessura`, `sobra`; `lado` (`externo`, `interno`), `recuo`, `sobra_em` (`mm` or `parede`), `furos` (`diametro`, `borda`) |
| `solda` | `faces1`, `faces2` (a point on each face), `perna`; `formato` (`plano`, `convexo`, `concavo`), `solido`, `comprimento` and `passo` or `vao` (intermittent), `alternado`, `tangentes`, `material`. The faces touch or have a gap of up to `folga_max` mm (default 1); above that the bead is not applied and the command errors |
| `reforco` | `em` (point near where two members meet), `aba`, `espessura`; `chanfro`, `aba2`, `trocar`, `lado` (`dois_lados`, `interno`, `externo`), `posicao` (`inicio`, `meio`, `fim`), `afastamento`, `repeticao` (`nenhuma`, `quantidade`, `espacamento`), `quantidade`, `espacamento` |

- `fina` is `{"espessura": expr, "lado": 0}`, with side 0, 1 or 2 (symmetric).
- The hole `forma` has `tipo`: `simples`, `rebaixado` (`diametro`, `profundidade`), `escareado` (`diametro`,
  `angulo`), `contrafurado` (`diametro`, `profundidade`, `angulo`).
- The primitive `forma` and the meaning of `a`, `b`, `c`, `d`, with `"0"` for what does not apply: `caixa` (width,
  depth, height), `cilindro` (radius, height), `esfera` (radius), `cone` (base radius, top radius, height), `toro`
  (major radius, minor radius), `cunha` (X, Y, Z, top X), `prisma` (sides, radius, height).
- The pattern `forma` has `tipo`: `linear` (`direcao`, `quantidade`, `espacamento`; `direcao2`, `quantidade2`,
  `espacamento2`, `total`) or `circular` (`eixo`, `quantidade`, `angulo`).
- The member `secao` and the order of `cotas`: `tubo_quadrado` (side, wall), `tubo_retangular` (width, height, wall),
  `tubo_redondo` (diameter, wall), `perfil_i`, `perfil_u` and `perfil_t` (height, flange, web, flange thickness),
  `cantoneira` (leg a, leg b, thickness), `barra_chata` (width, thickness), `barra_redonda` (diameter),
  `barra_quadrada` (side). `ancoragem` 0 is the section center, 1 to 8 the points of its box and 9 the centroid.
- Flange, hem, plate and stiffener point at geometry by point, like the fillet: the point applies to the body at that
  step.

### Faces and edges

`arestas` can be `"todas"`, `{"geradas_por": id}` or a list of points `[x, y, z]`, one **on** each edge.
Face numbering from another program means nothing here: the reference is always by geometry.

The point can be any point of the edge, up to 0.1 mm from it, but not at a vertex, where two edges are at the same
distance. The reader finds the edge in the body of that step and then follows that edge by owner and role. If no edge is
clearly the closest, the program does not choose: the command opens as "lost reference", with a warning. The midpoint of
the edge is the safest choice.

### Sketch

`plano`, `pontos`, `curvas` (required), `restricoes`, `tangentes` and `posicao`.

- **`pontos`:** `id`, `x`, `y` and `fixo`. Curves that share a point use the same id: that is how the profile closes.
- **`curvas`:** `id`, `construcao` and `geometria`, with `tipo`:

| `tipo` | Fields |
|---|---|
| `reta` | `a`, `b` |
| `circulo` | `centro`, `raio` (number) |
| `arco` | `centro`, `inicio`, `fim`, counterclockwise |
| `ponto` | `ponto` |
| `spline` | `pontos`, passing through them in order |
| `elipse` | `centro`, `inicio`, `fim`, `maior` (vector), `menor`, `t0`, `t1` |

- **`restricoes`:** `tipo`, `entidades` (ids) and, for dimensions, `valor`. `referencia: true` is a dimension that only
  measures. `invertida: true` says the expression is below zero and the geometry is already on the other side.

| Entities | Constraints | Dimensions (with `valor`) |
|---|---|---|
| 1 | `horizontal`, `vertical`, `fixa` | `comprimento`, `raio`, `diametro`, `angulo_reta` |
| 2 | `coincidente`, `paralela`, `perpendicular`, `igual`, `tangente`, `concentrica`, `ponto_medio`, `sobre_curva`, `horizontal_pontos`, `vertical_pontos` | `distancia`, `distancia_x`, `distancia_y`, `angulo`, `angulo_suplementar`, `distancia_ponto_reta` |
| 3 | `simetrica` | |

## Assembly

`nome` and `componentes`. Each component has `id`, `nome`, `origem`, `rotacao` (3 × 3 matrix, row by row) and, if
needed, `peca` (part id; without it, it is a group), `pai` (id of a component that comes **before** in the list), `fixo`
and `cor`. Positions are in the assembly system. Constraints between parts do not enter version 1.

## Minimal example

```json
{
  "formato": "fenkra-arvore",
  "format_version": 1,
  "unidades": "mm",
  "pecas": [{
    "id": "placa",
    "nome": "Placa",
    "parametros": [{ "nome": "L", "expressao": "40", "grandeza": "comprimento" }],
    "arvore": [
      { "id": "s1", "nome": "Perfil", "comando": {
        "tipo": "esboco", "plano": "XY",
        "pontos": [
          { "id": "a", "x": 0, "y": 0 }, { "id": "b", "x": 40, "y": 0 },
          { "id": "c", "x": 40, "y": 20 }, { "id": "d", "x": 0, "y": 20 }
        ],
        "curvas": [
          { "id": "l1", "geometria": { "tipo": "reta", "a": "a", "b": "b" } },
          { "id": "l2", "geometria": { "tipo": "reta", "a": "b", "b": "c" } },
          { "id": "l3", "geometria": { "tipo": "reta", "a": "c", "b": "d" } },
          { "id": "l4", "geometria": { "tipo": "reta", "a": "d", "b": "a" } }
        ],
        "restricoes": [{ "tipo": "comprimento", "entidades": ["l1"], "valor": "L" }]
      } },
      { "id": "e1", "nome": "Corpo", "comando": {
        "tipo": "extrusao", "esboco": "s1", "operacao": "unir",
        "termino": { "tipo": "cego", "distancia": "5" }
      } },
      { "id": "f1", "nome": "Canto", "comando": {
        "tipo": "filete", "raio": "2", "arestas": [[0, 0, 2.5]]
      } }
    ]
  }]
}
```

## What version 1 does not carry

Surfaces and other commands outside the table; in sheet metal, profile, curve or surface flange, pocket, stamp, louver,
flanged hole, corners, partial unfold, wall from a surface and hand-picked bend order; in structural, weld ending on a
plane, tube bend at the node, per-corner rule and free-outline stiffener; up-to-surface end condition; offset start and
second end condition of an extrude; hole with 3D points, its own direction, taper or modeled thread; variable fillet and
two-distance chamfer; pattern by points; external sketch geometry; parameters that are not numbers; dimension text
position; finish and texture; folders; PMI; assembly constraints.

On writing, Fenkra lists each of these commands, and what depended on it, in the `fora` field and in the on-screen
warning. The plane of a face becomes `plano_de_face` and follows the face; if the face had no name in the document yet, it
becomes `plano_fixo`. A model edge that guides a member becomes `{"pontos": [...]}`.
