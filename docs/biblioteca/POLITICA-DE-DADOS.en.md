# Data policy for standards and catalogs

[Português](POLITICA-DE-DADOS.md) · **English**

Consolidates [ADR 0008](../arquitetura/adr/0008-biblioteca-publica.md) (in Portuguese) and
[fontes-de-dados.md](fontes-de-dados.md) (in Portuguese). Applies to every JSON in `biblioteca/`. This is not legal advice;
the copyright and paid-standard points are on the list for the lawyer (B207).

## 1. Facts vs. tables

- **Dimensions, weights and properties are facts** and may be recorded.
- **Never copy**: the layout or order of a table, the notes, text, figures and drawings of a standard or
  catalog. Record the value and rebuild the structure with our own organization.

## 2. Levels

| Level | Meaning | Use |
|---|---|---|
| A | Public domain or compatible license | May be the main source |
| B | Public catalog or spreadsheet from a manufacturer or organization | Dimensions only, family by family, citing the page |
| C | Paid standard (ISO, DIN, EN, ABNT, ASTM, JIS...) | The standard is only the family name; dimensions come from A/B sources |
| X | Incompatible license (GPL) or unknown terms | Cross-checking only; never copy |

## 3. Source rules

1. **One source per value**, recorded with document, revision and page.
2. **Level C requires two independent sources**, at least one of which is not an aggregator (a site that
   only repeats another source). A value with a single source is marked as pending.
3. **Copying from a GPL source is forbidden** (level X), including the FreeCAD Fasteners Workbench
   (GPL-2.0): it is only for checking a value after obtaining it from another source.
4. A vague source ("project context", "reference table") is not a source. Every source is a document that
   another person can open.

## 4. License label in the JSON files

Required fields per family: `id`, `nome`, `norma`, `nivel`, `licenca`, `fontes` (each with document and
page or URL) and `confirmado_por`. Today the license of Fenkra's data is the label `"CC BY 4.0 (dados)"`,
still a **maintainer proposal** (ADR 0008). The required attribution is "Fenkra data library, CC BY 4.0",
plus the file's list of sources.

## 5. Terms of each source

For every level B source, keep a dated copy of the terms of use in force (PDF or page capture) in
`docs/biblioteca/termos/<source>-YYYY-MM-DD.*`, with the consultation date. Sources to collect: Gerdau,
Instituto Aço Brasil, AISC (the terms page returned HTTP 403 in the previous check), ArcelorMittal,
Vallourec, Ciser, Brasfixo, Vonder and the other catalogs used. No copy has been stored yet.

## 6. Automatic validation (to do)

A test should fail if any library JSON lacks a valid source, page and level, if a level C family has fewer
than two sources, or if the source is vague. The test lives in `crates/` and is not part of this file.

## 7. Known pending items

- `biblioteca/chavetas/din6885a.json`: source 1 ("project context") is vague and must be replaced by a
  citable A or B source; t2 still has a single source.
- `docs/arquitetura/reuso-opensource.md` (outside this task's files): fix the Fasteners Workbench entry to
  GPL-2.0, level X.
