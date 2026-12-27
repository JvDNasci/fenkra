# Round trip by format (B211)

[Português](ida-e-volta.md) · **English**

> The Portuguese original is generated from `crates/fenkra-conversor/tests/ida_e_volta.rs`; this translation is kept by
> hand, so check the [Portuguese table](ida-e-volta.en.md) if they differ. Each row writes a model built in code, reads it
> back and compares. In 2D: curves, texts and extent in millimeters. In 3D: solids, volume and box. To regenerate the
> original: `FENKRA_ATUALIZAR_IDA_E_VOLTA=1 cargo test -p fenkra-conversor --test ida_e_volta`.
> DWG is not counted because it depends on LibreDWG installed separately; the plumbing is checked in
> `tests/dwg.rs` with a fake program, and with the real one when it exists. 3DM requires openNURBS downloaded by
> `scripts/baixar_opennurbs.py`; its volume is that of the adaptive integration (`Shape::volume_preciso`).

| Format | Path | Out | Back | Result |
|---|---|---|---|---|
| DXF | part sketch | 6 curves, 80.000 × 50.000 | 6 curves, 80.000 × 50.000 | equal |
| SVG | part sketch | 6 curves, 80.000 × 50.000 | 6 curves, 80.000 × 50.000 | equal |
| DXF | drawing sheet | 5 curves e 1 text, 131.608 × 87.500 | 5 curves e 1 text, 131.608 × 87.500 | equal |
| SVG | drawing sheet | 5 curves e 1 text, 131.608 × 87.500 | 5 curves e 1 text, 131.608 × 87.500 | equal to 0.01 mm |
| IFC | parts (write and read) | 2 closed solids, 540000000 mm³, 4300.000 × 300.000 × 3000.000 | 2 closed solids, 540000000 mm³, 4300.000 × 300.000 × 3000.000 | equal |
| IFC | steel profile extrusion (read) | 2 closed solids, 6505000 mm³, 450.000 × 190.000 × 1000.000 | 2 closed solids, 6505000 mm³, 450.000 × 190.000 × 1000.000 | equal |
| DWG | sketch and sheet | DXF R2000 through dxf2dwg | DXF through dwg2dxf | with LibreDWG installed |
| 3DM | part with layers (write and read) | 1 closed solids e 1 open, 30869 mm³, 140.000 × 40.000 × 16.296; layers Chapas > Corte and Superfícies; 2 colors | 1 closed solids e 1 open, 30869 mm³, 140.000 × 40.000 × 16.296; layers Chapas > Corte and Superfícies; 2 colors | equal |
| PDF 3D | part | – | no open PRC library with a compatible license (ADR 0055) | out |
| STEP in XML | part | – | OpenCASCADE 8.0.1 does not ship part 28 (ADR 0055) | out |
