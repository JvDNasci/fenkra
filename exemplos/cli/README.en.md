# Ready-made fenkra-cli examples

[Português](README.md) · **English**

Each file has one JSON request per line and runs directly, in an empty folder:

```bash
mkdir saida
fenkra-cli --pasta saida servir < quadro_soldado.jsonl
```

In PowerShell:

```powershell
Get-Content quadro_soldado.jsonl | fenkra-cli --pasta saida servir
```

| File | What it does | What it writes |
|---|---|---|
| `quadro_soldado.jsonl` | 40x3 tube frame in an inverted U, miter, two base plates and four 3 mm fillet beads | `quadro.fkp`, `.fkx`, `.step`, `.pdf`, `.svg`, `.dxf`, `.fkd` |
| `suporte_chapa.jsonl` | 2 mm sheet metal U bracket with four holes and two flanges | `suporte.fkp`, `.step`, `suporte_corte_laser.dxf` (flat pattern), `.pdf`, `.svg`, `.dxf` |
| `montagem_parafusos.jsonl` | Two 8 mm plates joined by two M8x25 screws, 9 mm hole (0.5 mm clearance per side) | `uniao.fka`, `.step`, `.pdf`, `.svg`, `.dxf` |

`placa_furada.json` is a [script](../../docs/formatos/roteiro.en.md), with parameters, repetition and condition. Copy it
to the project folder and run it with other dimensions:

```bash
fenkra-cli --pasta saida roteiro placa_furada.json colunas=5 cantos=0 --saida placa.fkx
```

`fenkra-cli ajuda COMANDO` explains each command. Nothing is overwritten: to run again, use another folder.

The weld bead accepts touching faces or faces with a gap of up to `folga_max` (default 1 mm); the gap is reported in
`lista_de_solda`. Above the limit the bead is not applied and there is a warning.

To run the three and check everything at once:

```bash
python scripts/provar_exemplos_cli.py caminho/do/fenkra-cli
```

## Check calculations

Calculated by hand from the dimensions in the files. Mass in steel at 7850 kg/m³.

### Welded frame

| What | Calculation | Value |
|---|---|---|
| 40x3 tube area (sharp corner) | 40² − 34² | 444 mm² |
| Length along the axis (the miter does not change the volume) | 500 + 800 + 500 | 1800 mm |
| Tube volume | 444 × 1800 | 799,200 mm³ (6.274 kg) |
| Two base plates, side 40 + 2 × 20 = 80 | 2 × 80 × 80 × 8 | 102,400 mm³ (0.804 kg) |
| Total | | 901,600 mm³ (7.078 kg) |
| Box | X from −40 to 840, Y from −40 to 40, Z from −8 to 520 | 880 × 80 × 528 mm |
| Cut list (long point) | two columns 500 + 20; cross member 800 + 2 × 20 | 2 × 520 and 1 × 840 mm |
| Weld on the base plates | 4 faces × 40, twice | 160 + 160 mm |
| Weld at the corners | one line of the tube width, twice | 40 + 40 mm |
| Total welded | | 400 mm |

### Sheet metal bracket

| What | Calculation | Value |
|---|---|---|
| Base with four 9 mm holes | (100 × 60 − 4 × π × 4.5²) × 2 | 11,491.06 mm³ |
| Bend of each flange (radii 2 and 4) | π/4 × (4² − 2²) × 60 | 565.49 mm³ |
| Straight leg of each flange | 40 × 2 × 60 | 4,800 mm³ |
| Total | 11,491.06 + 2 × 5,365.49 | 22,222.03 mm³ (0.174 kg) |
| Box | 100 + 2 × 4; 60; 2 + 2 + 40 | 108 × 60 × 44 mm |
| Bend allowance | π/2 × (2 + 0.44 × 2) | 4.524 mm |
| Flat pattern | 100 + 2 × (4.524 + 40) by 60 | 189.048 × 60 mm |

### Assembly with screws

| What | Calculation | Value |
|---|---|---|
| Each plate with two 9 mm holes | (80 × 60 − 2 × π × 4.5²) × 8 | 37,382.13 mm³ (0.293 kg) |
| M8 head (dk 13, k 8) | π × 6.5² × 8 | 1,061.86 mm³ |
| M8x25 shank (without thread relief) | π × 4² × 25 | 1,256.64 mm³ |
| Hex socket (s 6, depth k/2 = 4) | √3/2 × 6² × 4 | −124.71 mm³ |
| Each screw | | 2,193.79 mm³ (0.017 kg) |
| Total | 2 × 37,382.13 + 2 × 2,193.79 | 79,151.85 mm³ (0.621 kg) |
| Box | 80 × 60; Z from 16 − 25 = −9 to 16 + 8 = 24 | 80 × 60 × 33 mm |
| Hole clearance | (9 − 8) / 2 | 0.5 mm per side |

The shank goes 9 mm past the two plates (25 − 16): the example uses no nut.
