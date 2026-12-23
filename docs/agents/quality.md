# Quality gates

- Every construction algorithm has tests for ordinary, parallel, coincident,
  infinite, undefined, and numerically near-degenerate cases.
- Test that only real affine objects are sent to the initial canvas renderer.
- Test that complex objects remain available to algebra, CLI, MCP, and scripts.
- Test project schema validation, format migration, deterministic serialization,
  and load-save-load equivalence.
- Test SVG output with golden fixtures for points, lines, styles, presets, grid,
  and hidden complex objects.
- Test CLI JSON schemas and exit codes. Data goes to stdout; failures and logs go
  to stderr.
- Test each `.ggb` fixture for converted objects, placeholders, and report
  contents. Assert that imported GGBScript does not execute.
- Test command-bar parsing, label ambiguity/conflicts, history, and completion.
- Test script command ordering, partial commit on failure, loop limits, and undo
  behavior.
- Run `cargo fmt --check`, `cargo clippy --workspace --all-targets`, `cargo test
  --workspace`, `cargo dylint --all -- --all-targets`, and relevant
  integration/golden tests before claiming a phase is complete.
- Delegate work with targeted checks while iterating (`cargo check -p <crate>`,
  `cargo test -p <crate>`, formatting of touched files) and the full gate suite
  once at the end of each delegated task, never repeatedly on every iteration.
- Keep `dylint.toml` honest: a disabled perfectionist rule needs a comment
  stating the project convention it conflicts with.

For platform adapter changes, also prove the Android build still compiles:

```bash
ANDROID_NDK_ROOT="$HOME/Android/Sdk/ndk/30.0.16248370" \
  cargo ndk -t arm64-v8a check -p geodesic_android
```

Device behaviour (touch, IME, file dialogs, theme, lifecycle) is verified on the
tablet; see [maintenance.md](maintenance.md).
