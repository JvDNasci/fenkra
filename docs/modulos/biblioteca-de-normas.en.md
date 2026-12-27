# Standards library

[Português](biblioteca-de-normas.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/biblioteca-de-normas.md](../benchmark/biblioteca-de-normas.md) (in Portuguese).

## ✅ Done

- **Materials and gauges** (Materials, gauges) — MATERIALS, SHEET_MATERIALS, SHEET_GAUGES.

## 🟡 Partial

- **Hole and thread tables** (hardware.rs) — METRIC M3–M20 "preliminary" and 7 thread standards. `BM-BIB-01`
- **Standard fasteners** (—) — ISO 4762, ISO 4017, DIN 933, ISO 4032, DIN 934, ISO 7089 from M3 to M20 (B29); pins, studs, self-locking nuts, ASTM/inch and sizes > M20 are missing. `B51`
- **Gear generator** (Gears) — Spur, helical (loft), internal and rack with calculation and pair in the assembly (B28); root fillet by the trochoid of the rack tool (with undercut followed through the intersection), minimum x correction computed and shown, Verify tab (Lewis on the generated tooth and Hertz, HTML report); the profile is redrawn on recompute when m, z, α, β, x, backlash or L change in the document table or in the configuration (`engrenagens_regen`); separate Shaft tab (each tab in its own scroll), with modeled metric thread, features measured from the edge and static shaft strength (von Mises, net section); tooltip with a diagram on each parameter; ISO 6336/AGMA not yet (no public source: the option warns). Bevel and worm/worm wheel (with throat) are in Transmission (B341). `B52`
- **Shaft and key generator** (Shaft and key) — Stepped shaft, DIN 6885 A key and hub keyway (B28); fixed profile in the document, without ring grooves, threads and strength calculation; t1 and t2 of DIN 6885-1 checked in two free sources on all rows. `B52`

## ❌ Not there yet

- **Aerospace and military fasteners** (—) — Public domain AN/MS/MIL sources on ASSIST (see [biblioteca/fontes-de-dados.md](../biblioteca/fontes-de-dados.md) (in Portuguese)). `CTX-HW`
- **Bearings** (—) —  `CTX-HW`
- **Pneumatic cylinders** (—) —  `CTX-HW`
- **Linear guides and screws** (—) —  `CTX-HW`
- **Rivets** (—) —  `B58`
