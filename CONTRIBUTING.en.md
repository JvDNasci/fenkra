# How to contribute to Fenkra

[Português](CONTRIBUTING.md) · **English**

Thank you for wanting to help. This guide says what we need in order to accept a contribution without
intellectual property risk. It applies to code, library data, documentation, icons and texts.

> The project license is LGPL-2.1-or-later ([ADR 0003](docs/arquitetura/adr/0003-licenca.md) (in Portuguese)). The
> copyright holder is named in the [CLA](CLA.md) (in Portuguese).

## Where to start (good first issues)

One person cannot build software this size alone: every bit of help counts, including from people working with an
AI assistant (it should read [AGENTS.md](AGENTS.md)).

- Look for issues labelled `good first issue` or `help wanted`. If there are none, open one saying what you want to do.
- Without OpenCASCADE: documentation, English texts (`textos_*.rs`), and the `fenkra-core`, `fenkra-dxf`,
  `fenkra-custos`, `fenkra-tolerancias` and `fenkra-escoamento` modules, which test on their own
  (`cargo test -p fenkra-custos`).
- Found a failure while using the program? The **Help fix this** link builds a report without your data.
- Before touching the core, the geometry engine or the file format, talk about it in an issue.

## 1. Contributor License Agreement (CLA)

Before your first pull request, read the [CLA](CLA.md) (in Portuguese) and write the acceptance sentence in the PR. Under
the CLA you keep ownership of your contribution and give the holder the right to distribute it under other
licenses as well. This makes it possible to offer an integrated solution later without closing the core,
which stays free. A `Signed-off-by` line (`git commit -s`) is still welcome, but it does not replace
accepting the CLA.

## 2. What must NOT get in

- GPL, AGPL, unknown-license or unlicensed code. Only code compatible with LGPL-2.1-or-later is accepted
  (MIT, BSD, Apache-2.0 with the caveat in ADR 0003, LGPL, ISC, zlib and similar). Check with
  `cargo deny check` once CI exists.
- Code, text, images, icons or screenshots from proprietary software or from its help and manuals.
  Studying public documentation is allowed, and so is rewriting it in your own words. Copying is not.
- Names of proprietary products or brands in code, interface or documentation, not even as compatibility
  claims. Write "advanced CAD software". Trusted free software may be named. Use the
  [glossary](docs/produto/glossario.en.md).
- Knowledge obtained under confidentiality or contract: anyone who accepted the license of a commercial
  CAD (EULA) or signed an NDA does not contribute what they learned under those terms.
- Reverse engineering of closed formats.

## 3. Provenance

- Every source you consult goes into [docs/arquitetura/procedencia.md](docs/arquitetura/procedencia.md) (in Portuguese).
- Code copied from a compatible third-party project must keep the original copyright notice and be listed
  in THIRD-PARTY-LICENSES.
- New dependency: state its license in the PR and update THIRD-PARTY-LICENSES.

## 4. AI-generated contributions

If a significant part was written or suggested by an AI tool, say so in the PR and name the tool. You are
still responsible for reviewing it, for making sure nothing was copied from an incompatible source, and for
accepting the CLA.

## 5. Data from standards and catalogs

Follow the [data policy](docs/biblioteca/POLITICA-DE-DADOS.en.md): dimensions are facts, but never copy
layout, notes, text or figures. Every library JSON declares source, page, level (A, B, C or X) and license.
Never copy values from a GPL source.

## 6. Project conventions

- Branch `develop`; one commit per backlog item, in Portuguese, quoting the ID (for example `B151`).
- New interface text always comes with its translation in `crates/fenkra-app/src/i18n.rs`.
- Tests build the document in code, recompute it and check status, volume and bounding box.
- `cargo test --workspace` must pass.
- An architecture decision becomes an ADR in `docs/arquitetura/adr/`.

## 7. Pull request checklist

- [ ] I accepted the [CLA](CLA.md) (in Portuguese) (acceptance sentence in my first PR).
- [ ] I wrote the contribution or have the right to submit it.
- [ ] There is no GPL/AGPL or unknown-license code, and no material from a proprietary product.
- [ ] I did not name proprietary brands.
- [ ] I declared AI use, if any.
- [ ] Standards data has source, page, level and license.
- [ ] I updated procedencia.md and THIRD-PARTY-LICENSES where needed.

> The pull request template with these boxes is in [.github](.github/PULL_REQUEST_TEMPLATE.md). The automatic
> check of CLA acceptance does not exist yet.
