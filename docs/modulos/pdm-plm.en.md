# PDM / PLM

[Português](pdm-plm.md) · **English**

Module status in Fenkra (alpha.26). Comparison with other CADs in [benchmark/pdm-plm.md](../benchmark/pdm-plm.md) (in Portuguese).

## ✅ Done

- **Versions and revisions** (Folder-based project) — fenkra-project: Version (with author and comment), Revision, restore a version as a new version, append-only journal (`.diario.jsonl`). ADR 0018.
- **States with a transition table** — `estados::Ciclo` in JSON (three-state model and model with approval), role and reason per transition, revision scheme (letters, numbers, preview 0.x) and checklist on release.
- **Shop package** (B612) — one button in the Changes and release window, `fenkra-cli pacote_fabrica` and the MCP tool of the same name generate, in a folder or ZIP, PDF, STEP, flat DXF of each sheet, NC1 of the profiles, parts list and cut list, with rule-based names and a warning about missing data before saving.
- **Costs from the command line** (B118) — `fenkra-cli custos PECA|X.fka` and the MCP tool `custos`: cost, margin and price with the folder's price model, pending items instead of zero and CSV.
- **Part-number rules by mask and environments** — `pn`: `{PREFIXO}`, `{ANO}`, `{TIPO}`, `{AMB}`, `{CAMPO:nome}`, `{SEQ:N}`; live preview in grey; the counter only advances after saving.
- **Save as with references and Pack** — `salvar_como` (4 modes, reference table, conflicts) and `pacote` (folder or zip, manifest, listed collisions, verification by reopening the package).
- **Document branches and merge (B130, core)** — `ramos`: a branch per document with its own id range, 3-way merge by feature `Id` (fields, parameters, order), conflict only on the same field, choice by side, overlap warning, main line protected by role with a reviewed request and check before merging in. The interface is missing (branch list and side by side in 3D).
- **Where used and repair links** — `relacoes`: list of who uses the part (with the assembly node), headers without opening the document, reference diagnosis and repair.

## 🟡 Partial

- **Lifecycle states** (States) — DocState without an approval flow. `CTX-PLM`
- **Product database and structure (BOM)** (JSON index) — JSON index with blake3 hash; no database or product structure. `CTX-PLM`
- **Part-number rules and environments** (PN with fixed prefix) — fenkra-project: FK- prefix + counter, duplicate blocking; no rule with fields or environments. `CTX-PN`
- **Vault in a shared folder** (Folder-based project (no lock)) — Folder-based project already exists; lock and conflict detection are missing (RF-GPR-025). `CTX-PN`

## ❌ Not there yet

- **Check-in/out and multi-user** (—) —  `CTX-PLM`
- **Where used and comparison** (—) —  `CTX-PLM`
