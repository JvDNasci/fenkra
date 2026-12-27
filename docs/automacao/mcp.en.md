# Fenkra MCP server

[Português](mcp.md) · **English**

`fenkra-mcp` lets an agent rebuild a part through commands: it reads a STEP file, builds the tree, compares it with the
target and corrects it. The result is a real tree, with dimensioned sketches and parameters, not an imported body.

It runs only on your machine, over stdio. The program opens no network connection. Whoever sends data to a model is the
client you use, and that is why the consent below exists.

## How to connect

The shortest way: in a terminal, in the Fenkra folder, run the command below and paste the result into the MCP server
configuration of your AI client. It only prints the text; it saves nothing.

```bash
fenkra-mcp --configuracao --pasta C:/projetos/minha-peca
```

The folder must exist. It is the only one the AI can read and write.

The MCP client starts the server. In its configuration, give the program and the arguments:

```json
{
  "mcpServers": {
    "fenkra": {
      "command": "C:/Fenkra/fenkra-mcp.exe",
      "args": ["--pasta", "C:/projetos/reconstrucao"]
    }
  }
}
```

| Argument | What it does |
|---|---|
| `--pasta DIR` | Required. The only folder the server reads and writes |
| `--liberar-step` | Explicit consent: what is read from a STEP file may go to the client's model |

## The STEP does not leave without your consent

The server does not know whether the model on the other side is local, and everything a tool returns reaches that model.
That is why `consultar_step` and `comparar_alvo` are refused, with the code `step_bloqueado`, until you start the server
with `--liberar-step`. Use the option with a local model, or if you agree to send this data to a remote model.

The consent is on the command line because only you write it: no tool turns it on. The file itself is never sent, only
the geometric summary (measurements, faces, edges, holes). This summary describes the part, so treat it as customer data.

**Known limit:** the block applies to STEP files. A `.fkp` part that already has an imported body opens with
`abrir_peca`, and its measurements reach the model. Do not leave in the folder what must not be read.

## Tools

| Tool | Purpose |
|---|---|
| `consultar_step` | Box, mass, faces, edges, planes, cylinders and holes of a STEP file. Requires consent |
| `nova_peca`, `abrir_peca` | Start from scratch or open `.fkx` and `.fkp` |
| `listar_parametros`, `definir_parametro` | Part parameters |
| `criar_plano`, `criar_esboco` | Offset plane, plane turned about an axis or lying on a planar face of the part (slanted flange); sketch with geometry, constraints and dimensions |
| `extrudar`, `furar`, `filetar`, `chanfrar` | The modeling commands |
| `desfazer` | Reverts the last command that changed the part |
| `recalcular`, `medir`, `topologia_modelo` | Status, measurements and topology of the part being edited |
| `ver` | Image of the part without an open application, by view (or four at once), with plane cut and zoom; returned as an image |
| `comparar_alvo` | Similarity checker against the target STEP. Requires consent |
| `salvar_peca`, `exportar_step`, `exportar` | Save into the folder (STEP or the format of the extension). Never overwrites without `sobrescrever` |
| `soldar`, `lista_de_solda` | Fillet weld bead between faces and the list of beads |
| `soldar_juntas` | One bead at each joint where a member touches another; skips those that already have a bead. The fillet size is informed, not designed |
| `escada_guarda_corpo` | Platform stair or guardrail, with the geometric check of Annex III of NR-12 |
| `analisar_estrutura`, `interferencias` | Frame analysis with steel verification, stair and guardrail connected by contact and combination envelope (preliminary sizing: the engineer approves), and parts that occupy the same space |
| `editar_membros` | Profile, orientation and fit of several members at once |
| `verificar_soldas` | Utilization of each bead with the frame forces, or the reason it cannot be checked |
| `detalhar` | Complete 2D drawing in PDF, SVG, DXF or DWG |
| `criar_desenho`, `adicionar_vista`, `cotar`, `anotar_solda`, `balonar`, `adicionar_tabela`, `estado_desenho`, `exportar_desenho`, `salvar_desenho` | The same drawing in steps |
| `ajuda` | Fields and example of each command |
| `revolucionar`, `criar_padrao`, `espelhar`, `criar_casca`, `criar_primitiva` | Generated from the published tree schema (B420): each command `tipo` of the format without a hand-written tool becomes one, with the input schema taken from the file. A new type in the format arrives as `adicionar_<tipo>` |
| `selecionar` | Semantic selection: in words (`descricao`: "face superior", "aresta mais longa", "maior face", "furos de 8 mm") or by fields: side (topo, base, frente, tras, esquerda, direita or normal), type, radius, order by length or area and the closest to a point. Ties all come back. Returns `pontos` for filetar, chanfrar, criar_aba and criar_casca |
| `reconhecer_features` | Holes, fillets and chamfers inferred from the geometry of the part being edited |
| `verificar` | Part requirements (B418), declared in it or passed in the call: mass, holes, clearance, interference, box and parameter propagation, with a result per requirement |
| `consultar_biblioteca` | Fastener families, sizes, dimensions and clearance hole range |
| `inserir_da_biblioteca` | Generates the standard part (family, size, length), saves the `.fkp` in the folder and, with an assembly being edited, inserts it as a component. An identical existing file is reused; a different one with the same name is refused |
| `definir_chapa` | Turns sheet metal on in the part or changes thickness, radius, K-factor, compensation and reliefs; `planificada` measures and shows the unfolded part |
| `criar_parede_chapa`, `criar_aba`, `criar_bainha`, `dobrar_chapa` | Sheet metal, generated from the schema: wall from a closed sketch, flange and hem on an edge (point on it, from `selecionar`), sketched bend |
| `fechar_canto`, `aliviar_canto`, `recortar_chapa` | Sheet metal: corner between two flanges, relief at the vertex and cutout that follows the bend |
| `criar_membro`, `criar_placa_extremidade`, `criar_reforco` | Structural, generated from the schema: profiles on the lines of a sketch or reference, with corner treatment; plate at the end; stiffener where two members meet |
| `lista_de_corte` | Structural: one item per equal profile, length and end cut, with quantity, bars, material, angle of each end and total length |
| `nova_montagem`, `inserir_componente` | Assembly next to the part; components are `.fkp` parts of the folder (save with `salvar_peca`), and the first one comes in fixed |
| `restringir`, `mover_componente` | Coincident, contact, distance, angle, parallel and perpendicular between faces (point on them in the world), planes or axes of the part origin; moving reapplies the constraints |
| `ver_montagem`, `lista_de_pecas` | Position, degrees of freedom, volume and box of each component and of the whole; parts list by level |
| `salvar_montagem` | Saves `.fka`, which the application opens with the constraints, or `.fkx` (components and positions) |
| `abrir_montagem` | Reopens a `.fka` from the folder root, with constraints, joints and couplings |
| `criar_junta`, `limitar_junta`, `mover_junta` | Joint with motion, range of each degree and position; the limit holds, and the answer gives the requested and reached values |
| `acoplar_juntas` | Gear, rack and pinion or cable between two joints |
| `conferir_interferencia` | Common volume between parts, static or along a joint |
| `criar_prendedores` | Bolts or rivets from the library in the assembly holes, with washers and nut, in the standard length. With the `id` of an existing set, changes only what the request brings |
| `verificar_prendedores` | Force in each fastener from the assembly equilibrium and whether it and the plates hold, with the calculation, the source and the smallest size that passes. Whatever lacks data comes out as not checked |
| `quatro_barras` | Four-bar linkage (planar or with crossed axes) or five-bar with 2 motors: `estudar` gives statistics, proposals and curves; `criar` generates the parts and the assembly with its joints |
| `simular_pessoa` | A person follows a script in the assembly (walk, climb, open the door, lean, squat, kneel, go down): checks collision, clearance, reach, balance and posture for three bodies, stores the animation and writes an HTML page |
| `colorir` | Color of the part, of an item or of a component |
| `ver_publicacoes`, `vincular`, `atualizar_vinculos` | Value published by one part and followed by another or by the assembly. Writing into a part requires `sobrescrever` |
| `salvar_recurso`, `ver_recursos`, `inserir_recurso`, `atualizar_recurso` | User feature: commands stored in a `.fku` with published inputs and parameters, placed in other parts and rebuilt when the definition changes |
| `roteiro` | Sequence of commands with parameters, repetition and condition ([format](../formatos/roteiro.en.md)); `simular` shows beforehand what would come out |
| `criar_transicao`, `varrer` | Generated from the schema: solid from sections and profile along a curve |
| `listar_comandos` | Discovery: filters the tools by word and says what does not yet go through the server (cam, path and subassemblies, advanced sheet metal commands, weld and structural corner rules) |

The fields follow the [tree format](../formatos/arvore.en.md), and the answers follow the
[JSON contract](../formatos/api-json.en.md).

## Resources

| Address | Content |
|---|---|
| `fenkra://arvore` | The part being edited, as `.fkx` |
| `fenkra://relatorio` | Status of each item, measurements and the last comparison |
| `fenkra://comandos` | The session's command sequence |

## What stays in the folder

Each session saves its commands in `comandos/sessao-NNN.jsonl`, and the next session uses the next number. That file is
the artifact: the conversation with the model changes, the sequence does not. Assembly commands go into it too, and
`desfazer` reverts part and assembly together. To rebuild the part without an agent:

```bash
fenkra-cli --pasta projeto reproduzir comandos/sessao-001.jsonl --saida peca.fkx
```

## Security

- No code execution: the tools are a fixed list, and none accepts a script, macro or system command.
- No access outside the folder, including through a symbolic link or junction.
- A STEP file is read in a separate process: if it crashes the reader, the session continues.
- The part built by the agent is computed in the server process. A serious kernel failure at that point ends the
  server, but the record already saved lets you rebuild the part.

## Protocol versions

It serves clients with the `initialize` handshake (2024-11-05 to 2025-11-25) and requests with their own version in
`_meta` (2026-07-28), including `server/discover`. The part state lives in the server process, one per client.

## What to expect

Prismatic parts with holes, pockets and fillets are the good case, and so are sheet metal brackets, profile frames and
assemblies of a few parts with position constraints. Organic parts, large assemblies or mechanisms are not. The automated
test rebuilds the parts with a scripted agent, not a model: it proves that the tools are enough, not that a specific
model can do it.
