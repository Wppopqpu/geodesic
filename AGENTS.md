# Geodesic Agent Guide

## Project Mission

Geodesic is a Rust rewrite inspired by GeoGebra Classic 6.
It is a desktop-first dynamic geometry application with a strict separation
between its geometric core and its adapters:

- Bevy renders the geometric canvas.
- `bevy_egui` provides application chrome, inspectors, toolbars, dialogs,
  theming, and the command bar.
- The core is reusable without a GUI by the CLI, SVG renderer, and AI adapters.
- Project documents use an S-expression format and can contain Steel scripts.
- The kernel supports complex projective geometry while the initial canvas
  renders only the real affine chart.

Do not treat this as a line-by-line Java port. Preserve user-observable
geometric semantics where they are explicitly in scope, but design idiomatic
Rust boundaries and types.

The `geogebra-src/` directory contains the GeoGebra source code. Consult it as
an implementation reference when developing corresponding behavior, while
respecting the licensing constraints below.

## Product and License Constraints

- Geodesic is licensed under AGPL-3.0-only. Every distribution must include the
  `LICENSE` file. Releases up to v0.1.2 retain their original non-commercial
  notice.
- Network-facing adapters must offer Corresponding Source to remote users as
  required by AGPL section 13.
- Add only dependencies and external assets whose licenses are compatible with
  AGPL-3.0-only, and record external assets in `assets/ASSET_MANIFEST.md`.
- No GeoGebra UI assets are bundled. Toolbar icons are vector drawings generated
  from the geodesic sources in `crates/geodesic_gui/icons/`.
- Do not add GeoGebra assets or language files without recording their source
  path and license in an asset manifest and restoring the required attribution.
- Do not imply that GeoGebra endorses this project. Do not use GeoGebra
  trademarks beyond any applicable license and attribution requirements.
- GeoGebra source code is EUPL 1.2. Do not copy source code into this project
  without checking the resulting licensing obligations. Reimplement behavior
  from documented semantics and tests where possible.

## Documentation

This file is the entry point. Read the guide that owns the area you are about
to change:

| Guide | Contents |
| --- | --- |
| [docs/agents/domain.md](docs/agents/domain.md) | Domain glossary; use these terms in code, docs, CLI output and errors |
| [docs/agents/product.md](docs/agents/product.md) | Confirmed product decisions and scope |
| [docs/agents/architecture.md](docs/agents/architecture.md) | Crate boundaries and implementation order |
| [docs/agents/quality.md](docs/agents/quality.md) | Quality gates and required test coverage |
| [docs/agents/maintenance.md](docs/agents/maintenance.md) | Toolchains, commands, Android setup, release, disk hygiene |

## Quick Commands

```bash
cargo qfmt
cargo qcheck
cargo qclippy
cargo qtest
cargo qdylint
cargo run -p geodesic_gui      # desktop application
scripts/android.sh build      # Android APK
scripts/android.sh run        # install and launch on the tablet
```

Use the project-local Cargo aliases for normal agent iteration. They suppress
successful Cargo progress while preserving failures; `qtest` may still show the
test harness summary. The complete quality gate intentionally invokes the
underlying commands so it can capture and report every warning and error.

See [docs/agents/maintenance.md](docs/agents/maintenance.md) for the alias
definitions, environment variables, and Android toolchain details behind these
commands.

## Agent Rules

- Read this file and the owning guide before changing the workspace or public
  behavior.
- Preserve the domain glossary. If a new term or invariant is needed, define it
  in [docs/agents/domain.md](docs/agents/domain.md) before spreading an ambiguous
  name through code.
- Do not broaden compatibility, scripting capabilities, export formats, or
  geometry scope silently. Propose a new milestone and tests first.
- Do not add a dependency solely for convenience without documenting why an
  existing workspace boundary or standard-library solution is insufficient.
- Avoid panics in project loading, import, command handling, scripting, CLI, and
  rendering paths; return domain-specific errors with useful context.
- Keep dependencies and platform-specific code at adapter edges.
- Do not modify or redistribute GeoGebra assets without maintaining the asset
  manifest and required attribution.
- Update the owning guide when a decision, invariant or workflow changes. Keep
  AGENTS.md as the index, not a duplicate.
- Never commit build artifacts (`target/`, `jniLibs`, generated Android
  resources, APKs). Use conventional commit prefixes and one logical change per
  commit.
