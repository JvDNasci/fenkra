# Automation without the interface: commands and JSON contract, version 1

[Português](api-json.md) · **English**

The same set of commands serves the command line (`fenkra-cli`), the [Python API](../../python/fenkra/__init__.py) and
the [MCP server](../automacao/mcp.en.md). None of them interprets code: there is a closed list of commands, with data in
JSON. **Decision:** [ADR 0039](../arquitetura/adr/0039-automacao-e-servidor-mcp.md) (in Portuguese).

## Rules that apply to all

- **Folder:** every path stays inside the given folder (`--pasta`). Any `..`, path on another drive, alternate data
  stream, device name, and link or junction leading outside fails with `caminho_fora`.
- **Overwriting:** nothing replaces an existing file without `sobrescrever: true` (`--sobrescrever`). The file appears
  whole or not at all: writing goes through a temporary file next to the destination.
- **Units:** millimeters and degrees. Values come out rounded to 1e-6.
- **Stability:** a new field does not change the version. Changing the meaning of a field, or removing it, changes `api`.

## Response

```json
{ "api": 1, "ok": true, "resultado": { } }
{ "api": 1, "ok": false, "erro": { "codigo": "ja_existe", "mensagem": "texto para gente" } }
```

Decide by `codigo`, never by `mensagem`.

| `codigo` | When |
|---|---|
| `argumento` | A field is missing or the type is wrong |
| `comando_desconhecido` | The command does not exist |
| `caminho_fora` | The path leaves the folder or is not allowed |
| `ja_existe` | The file exists and `sobrescrever` was not given |
| `formato` | Unaccepted extension, or a file of another format or version |
| `leitura`, `gravacao` | Failed to open or save |
| `sem_peca`, `sem_solido`, `sem_historico` | No part open, part without a solid, nothing to undo |
| `arvore` | The command does not pass the `.fkx` schema or does not build. The tree stays as it was |
| `arvore_incompleta` | The part has commands outside `.fkx`: it measures, changes parameters and exports, but takes no new item |
| `parametro` | The expression does not evaluate. The parameter stays as it was |
| `kernel` | OpenCASCADE refused the operation |
| `queda`, `tempo` | The isolated reader crashed or exceeded the limit. The session continues |
| `step_bloqueado` | MCP only: the `--liberar-step` consent is missing |

A command that enters the tree but fails to compute is not a call error: the response carries `status: "erro"` and the
`mensagem`, and `desfazer` reverts it. That way the person sees what failed.

## Commands

| Command | Arguments | `resultado` |
|---|---|---|
| `versao` | | `api`, `programa`, `kernel` |
| `comandos` | | `comandos` |
| `formatos` | | `formatos` (name, extensions, reads, writes, carries, provider), `conversores_externos` (the person's sheets and their status), `exportar` (extensions of the command) |
| `nova_peca` | `nome` | `nome` |
| `abrir` | `arquivo` (`.fkx`, `.fkp`) | `arquivo`, `editavel`, `fora` |
| `salvar` | `arquivo` (`.fkx`, `.fkp`), `sobrescrever` | `arquivo`, `fora` |
| `exportar` | `arquivo` (`.step`, `.iges`, `.stl`, `.3mf`, `.obj`, `.ifc`, `.brep`, `.3dm`, `.ply`, `.amf`, `.off`, `.3ds`, `.gltf`, `.glb`, `.wrl`, `.x3d`, `.dae`, `.usda`, `.usdz`, `.nc1`, `.dxf` of the flat sheet), `sobrescrever`, `montagem` | `arquivo`; `arquivos` when more than one comes out (`.obj` with `.mtl`, one `.nc1` per item) |
| `soldar` | fields of the `solda` type of the [tree format](arvore.en.md) | status, volume and box |
| `lista_de_solda` | | `linhas` (perna, caminhos, trechos, comprimento, soldado, volume, folga), `comprimento_soldado_total` |
| `editar_membros` | `membros`, `designacao`, `familia`, `angulo`, `espelhar`, `ancoragem`, `canto`, `folga`, `corte`, `parede`, `face`, `rasgo`, `ordem` | `mudados`, `com_problema`, `observacao` |
| `verificar_soldas` | `fw`, `fy`, `apoios`, `cargas`, `distribuidas`, `articuladas`, `peso_proprio` | `linhas` (estado, motivo, aproveitamento, perna_necessaria, esforcos, pior_ponto, conta, avisos), counts and `memorial` |
| `detalhar` | `saida` (`.pdf`, `.svg`, `.dxf`, `.dwg`; text or list), `peca`, `montagem`, `formato`, `escala`, `vistas`, `corte`, `tabelas`, `cotas`, `solda`, `baloes`, `norma`, `nome`, `sobrescrever` | `formato`, `escala`, `vistas`, `cotas`, `tabelas`, `conferencia`, `avisos` |
| `criar_desenho`, `adicionar_vista`, `cotar`, `anotar_solda`, `balonar`, `adicionar_tabela` | the same request, in steps | sheet state |
| `desenho`, `exportar_desenho`, `salvar_desenho` | `arquivo`, `sobrescrever` | sheet state; saves (`.fkd` is the editable drawing) |
| `ajuda` | `comando` | fields, example and next step |
| `arvore` | | the whole `.fkx` file |
| `parametros` | | `parametros`: `nome`, `expressao`, `valor`, `grandeza`, `comentario`, `publicado` |
| `definir_parametro` | `nome`, `expressao`, `grandeza`, `publicado` | `nome`, `expressao`, `valor` |
| `criar_plano` | `deslocamento`, `base`, `id`, `nome` | `id` |
| `criar_esboco` | fields of `esboco` in [`.fkx`](arvore.en.md), `id`, `nome` | `id`, `status`, `graus_de_liberdade`, `convergiu`, `volume` |
| `extrudar`, `furar`, `filetar`, `chanfrar` | fields of the command in `.fkx`, `id`, `nome` | `id`, `status`, `mensagem`, `volume` |
| `desfazer` | | `itens` |
| `recalcular` | | `status`, `itens`, `corpos`, `volume`, `area`, `faces`, `caixa`, `erro_de_parametro` |
| `relatorio` | | that of `recalcular`, plus `comparacao` and `registro` |
| `medir` | | `contagem`, `caixa`, `massa` |
| `ver` | `vista` (`frente`, `tras`, `topo`, `base`, `esquerda`, `direita`, `iso`, `todas`), `corte` (`eixo`, `posicao` in mm, `lado` `menor` or `maior`), `zoom`, `largura`, `altura` (64 to 2400), `arestas`, `fundo`, `saida` (`.png`), `sobrescrever` | `vista`, `largura`, `altura`, `caixa`, `corte`, `aviso` and `arquivo`; without `saida`, `imagem_base64` and `tipo` (PNG) |
| `topologia` | `arquivo` (absent: the open part), `secoes`, `limite` | see below |
| `comparar` | `alvo`, `arquivo` (absent: the open part), `tolerancias` | see below |
| `reproduzir` | `arquivo` (`.jsonl`) | `comandos` |
| `registro` | | `arquivo`, `comandos` |
| `adicionar` | `tipo` (any `comando.tipo` of [`.fkx`](arvore.en.md): `revolucao`, `casca`, `primitiva`, `padrao`, `espelho`, `parede_chapa`, `aba`, `bainha`, `dobra`, `membro`, `placa_extremidade`, `reforco`...), its fields, `id`, `nome` | `id`, `status`, `mensagem`, `volume` |
| `selecionar` | `descricao` (in words: "face superior", "aresta mais longa"), `alvo` (`arestas`, `faces`), `lado`, `extrema`, `tipo`, `raio`, `ordem` (`maior`, `menor`), `perto`, `quantas` | `quantidade`, `pontos`, `itens` (with `comprimento` on edges and `area` on faces) |
| `biblioteca` | `busca`, `familia`, `tamanho`, `furo` | families or sizes with dimensions |
| `inserir_da_biblioteca` | `familia`, `tamanho`, `comprimento`, `arquivo` (`.fkp`), and those of `inserir_componente` | `arquivo`, `peca`, `gerado`, `componente` |
| `lista_de_corte` | | `linhas` (`item`, `designacao`, `comprimento`, `quantidade`, `barras_por_peca`, `material`, `angulo_ponta1`, `angulo_ponta2`, `ponta_longa`), `pecas`, `comprimento_total` |
| `verificar` | `requisitos` | `ok`, `falhas`, `resultados` |
| `definir_chapa` | fields of `chapa` in `.fkx` (`espessura`, `raio`, `fator_k`, `planificada`, `material`, `metodo`, `compensacao`, `alivio`, `alivio_forma`, `canto`); only those given change | `chapa`, `status`, `volume`, `caixa` |
| `nova_montagem` | `nome` | `nome` |
| `inserir_componente` | `arquivo` (`.fkp`), `id`, `nome`, `origem`, `rotacao` (3 × 3, row by row), `fixo` | `id`, `nome`, `arquivo`, `fixo` |
| `restringir` | `tipo` (`coincidente`, `contato`, `distancia`, `angulo`, `paralela`, `perpendicular`), `a` and `b` (`componente` with `face`, `plano`, `eixo` or `ponto`), `valor`, `invertida`, `alinhamento`, `lado_invertido`, `id` | `id`, `status`, `convergiu`, `residuo`, `graus_de_liberdade`, `falhas` |
| `mover_componente` | `componente`, `origem`, `rotacao`, `deslocar`, `girar` (`eixo`, `angulo`, `centro`) | `origem`, `rotacao`, `fixo` and the solver report |
| `montagem` | | `componentes` (position, degrees of freedom, volume, box), `restricoes`, `solucao`, `volume`, `caixa` |
| `bom` | `nivel` (`topo`, `pecas`, `estruturada`) | `linhas` (`item`, `nome`, `quantidade`, `arquivo`, `pn`, `volume_unitario`), `itens`, `pecas` |
| `salvar_montagem` | `arquivo` (`.fka`, `.fkx`), `sobrescrever` | `arquivo`, `fora` |
| `abrir_montagem` | `arquivo` (`.fka` in the folder root) | same as `montagem` |
| `criar_junta` | `tipo` (`revolucao`, `prismatica`, `cilindrica`, `parafuso`, `esferica`, `planar`, `rigida`), `a`, `b`, `limites`, `passo`, `id`, `nome` | `id`, `valores`, `limites`, `no_batente` and the solver report |
| `limitar_junta` | `junta`, `limites` (`giro`, `curso`, `curso_x`, `curso_y`, `inclinacao`: `[minimum, maximum]`, with `null` on the open end) | same as `criar_junta` |
| `mover_junta` | `junta`, `valor`, `grau` | `pedido`, `alcancado`, `no_batente`; `status` is `aviso` when it did not get there |
| `acoplar_juntas` | `tipo` (`engrenagem`, `pinhao_cremalheira`, `cabo`), `a`, `b`, `razao`, `id` | `id`, `razao` |
| `conferir_interferencia` | `tolerancia`, `contato`, `varrer` (`junta`, `grau`, `de`, `ate`, `posicoes`) | `livre`, `pares` (`a`, `b`, `tipo`, `volume`, `caixa`); with `varrer`, `posicoes` and `primeira_interferencia_em` |
| `criar_prendedores` | `id`, `nome`, `familia`, `tamanho`, `comprimento` (mm or `auto`), `superior`, `inferior` (washer and nut families), `componentes`, `furos`, `pontos` (`componente`, `ponto`, `sentido`), `folga` (0, 1, 2), `classe`, `aperto` (N), `atrito` | `id`, `nome`, `tamanho`, `prendedores` (`nome`, `comprimento`, `componentes`), `avisos` |
| `verificar_prendedores` | `conjunto`, `cargas` (`componente`, `ponto`, `forca` in N, `momento` in N·m), `so_carga`, `classe`, `aperto`, `atrito`, `chapas` (`{"id": {"material", "fu"}}`), `majoracao` (default 1.5), and the fields of `simular_mecanismo` | `estado` (`verificada`, `reprovada`, `nao_verificada`), `motivo`, `aproveitamento` (1 = at the limit), `apoio`, `casos` (force and moment at the joint), `prendedores` (`corte_n`, `tracao_n`, `manda`, `caso`, `contas`), `sugestao` (`tamanho`, `furo_mm`, `aproveitamento`, `atual`) or `sem_sugestao`, `avisos` |
| `quatro_barras` | `acao` (`estudar`, `criar`), `barras` (4, 5), `medidas` or `pares` or `curso`, `razao_tempo`, `transmissao_minima`, `faixa`, `base`, `torcao`, `s2`, `s4`, `quantidade`, `semente`, `proposta`, `ramo`, `tolerancia`, `posicoes`, `relatorio`; to create, `largura`, `espessura`, `pino`, `folga`, `material`, `em_pe`, `inicio`, `nome`, `prefixo`, `sobrescrever` | estudar: `escolhida` (`medidas`, `curso`, `curvas`...), `estatistica`, `propostas`, `leitura`; criar: `medidas`, `secao`, `inicio`, `arquivos`, `componentes`, `juntas`, `solucao` |
| `simular_pessoa` | `nome`, `inicio` (`ponto`, `giro`), `roteiro` (list of steps with `acao`, `nome` and the fields of the action), `corpos` (`sexo`, `percentil`), `relatorio`, `sobrescrever` | `manequim`, `duracao`, `quadros`, `corpos`, `acoes` (`nome`, `inicio`, `fim`, `rula`, `reba`, `choques`: `peca`, `parte`, `entra`, `t`, `onde`), `conclusoes` (`gravidade`, `acao`, `o_que`, `medida`), `aviso`, `relatorio`, `pecas_que_nao_fecharam`, `pecas_sem_conferir` |
| `colorir` | `cor` (`[r, g, b]`, `"#rrggbb"` or `null`), `item`, `componente` | the applied color |
| `publicacoes` | `arquivo` | `publicacoes` (`nome`, `tipo`, `valor`) |
| `vincular` | `de`, `publicacao`, `para`, `parametro`, `sobrescrever` | `parametro`, `valor` |
| `salvar_recurso` | `arquivo` (`.fku`), `itens`, `nome`, `descricao`, `entradas` (`nome`, `descricao`, `onde`: `item.campo`), `publicados` (name, or `nome`, `descricao`, `minimo`, `maximo`), `sobrescrever` | `arquivo`, `entradas`, `parametros` |
| `recursos` | `arquivo` | from the file: `entradas`, `parametros`; from the part: `recursos` (`id`, `recurso`, `desatualizado`, `itens`) |
| `inserir_recurso` | `arquivo`, `id`, `entradas`, `valores` | `id`, `itens`, `parametros`, `status`, `volume` |
| `atualizar_recurso` | `id`, `entradas`, `valores` | `atualizados`, `status`, `volume` |
| `roteiro` | `arquivo` (`.json`) or `roteiro` ([format](roteiro.en.md)), `valores`, `simular` | `comandos`, `parametros`, `gravados`, `ultimo`; with `simular`, the list of commands |
| `atualizar_vinculos` | `sobrescrever` | `vinculos_atualizados`, `sem_origem`, `pecas_regravadas`, `parametros_da_montagem` |

## Topology

`secoes` chooses among `caixa`, `massa`, `faces`, `arestas`, `planos` and `cilindros`; without it, all come back.
`contagem` always comes. `limite` truncates faces and edges (default 2000), and `cortado: true` warns about it.

| Section | Fields |
|---|---|
| `caixa` | `min`, `max`, `tamanho` |
| `massa` | `volume`, `area`, `centroide`, `inercia` (principal moments in increasing order, density 1) |
| `faces` | `indice`, `tipo` (`plano`, `cilindro`, `cone`, `esfera`, `toro`, `livre`), `area`, `ponto` (on the face), `direcao`, `arestas`, `raio` |
| `arestas` | `indice`, `tipo`, `faces`, `meio`; `reta`: `a`, `b`; `arco` and `circulo`: `centro`, `raio`, `normal`, `inicio`, `fim`, `angulo` |
| `planos` | `normal`, `deslocamento`, `area`, `faces`: coplanar faces grouped |
| `cilindros` | `face`, `origem`, `eixo`, `raio`, `diametro`, `inicio`, `fim`, `interno`, `area` |
| `furos` (comes with `cilindros`) | `diametro`, `eixo`, `inicio`, `fim`, `comprimento`, `faces` |

In `faces`, `direcao` is the outward normal for a plane and the axis for a cylinder, cone and torus. A hole is a group of
cylindrical faces facing the axis, with the same axis and radius, that closes the turn: a STEP file often brings it in two
halves. An inside rounded corner has `interno: true`, but it is not a hole.

## Comparison

Both bodies are in the same coordinate system: there is no automatic alignment.

```json
{ "aprovado": false,
  "medidas": [{ "nome": "volume", "alvo": 100, "modelo": 90, "desvio": 0.1, "tolerancia": 0.005, "ok": false }],
  "furos": { "ok": false, "alvo": 2, "modelo": 1, "faltam": [], "sobram": [], "deslocados": [], "diametro_errado": [] },
  "distancia": { "maxima": 4.2, "media": 0.3, "onde": [0, 0, 8], "fracao": 0.03, "tolerancia": 0.01, "ok": false } }
```

`medidas` holds `volume`, `area`, `centroide`, `caixa` and `inercia`. `distancia` is the largest separation between the
surfaces, sampled both ways on the mesh, and `onde` is the point.

| Tolerance | Default | Meaning |
|---|---|---|
| `volume`, `area`, `inercia` | 0.005; 0.01; 0.01 | Fraction of the target value |
| `centroide`, `caixa`, `distancia` | 0.005; 0.005; 0.01 | Fraction of the target diagonal |
| `furo_diametro`, `furo_posicao` | 0.01; 0.05 | Millimeters |

## Command record

With recording on (always, in MCP), each command that changes the model becomes a line in `comandos/sessao-NNN.jsonl`,
immediately. The first line is `{"formato": "fenkra-comandos", "format_version": 1, ...}`; the others,
`{"comando": ..., "args": ...}`. `reproduzir` rebuilds the part without any agent and refuses any command that does not
change the model.

## Command line

```bash
fenkra-cli --pasta projeto recalcular suporte.fkx
fenkra-cli --pasta projeto definir suporte.fkx L 120 --saida suporte-120.fkx
fenkra-cli --pasta projeto exportar suporte-120.fkx suporte-120.step
fenkra-cli --pasta projeto cilindros cliente.step
fenkra-cli --pasta projeto comparar cliente.step suporte-120.fkx
```

Exit code: 0 ok, 1 command error (with the error JSON), 2 wrong usage. `fenkra-cli servir` handles one request per line,
`{"id": 1, "comando": "versao", "args": {}}`, and returns the response with the same `id`.

`fenkra-cli ajuda COMANDO` explains each command with an example. `detalhar` has its own command line form:

```bash
fenkra-cli --pasta projeto detalhar quadro.fkp --saida desenho.pdf
```

Complete examples (welded frame, sheet metal bracket and bolted assembly) in
[exemplos/cli](../../exemplos/cli/README.en.md). Numbers are accepted where the format asks for text.

## Python

Standard library only. Copy the `python/fenkra` folder into your project, or put `python/` on `PYTHONPATH`. The program
comes from the `programa` argument, the `FENKRA_CLI` variable or the `PATH`.

```python
from fenkra import Fenkra, FenkraErro

with Fenkra("projeto") as f:
    f.abrir("suporte.fkx")
    f.definir_parametro("L", 120)
    print(f.medir()["massa"]["volume"])
    print(f.furos("cliente.step"))
    f.exportar("suporte-120.step")
```

A failure becomes `FenkraErro`, with `codigo` and `mensagem`. `f.chamar(comando, **args)` reaches any command in the table.

## Actionable errors

Every error comes with `codigo`, `mensagem` and `sugestao` (what to do next). The item that fails to compute (response of
`extrudar`, `furar`, `filetar`, `chanfrar` and each item of `recalcular`) also carries `codigo` (`E-REF-001`,
`E-DEP-001`, `E-SOL-001`, `E-SUP-001`, `E-SKT-001`, `E-VAL-001` or `E-GER-001`), `item`, `campo` (when the message names
one), `sugestao` and `acao` (`refazer_referencia`, `corrigir_antes`, `ajustar_valor` or `refazer_contorno`); with
`corrigir_antes`, `corrigir_primeiro` comes too. These are the same codes as the Repair assistant in the interface.
