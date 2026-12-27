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
- Run `scripts/quality-gate.sh` once at the end of each delegated task before
  claiming a phase is complete. It serially runs Rust formatting, workspace
  Clippy, workspace tests, Dylint, Android Java debug unit tests, and the
  arm64/API 26 Android Rust check. Use the individual commands only for
  targeted iteration or to diagnose a failed gate, not as a second copy of the
  complete gate. Clippy and Dylint warnings are gate failures: clean every
  warning and rerun the gate instead of treating exit code zero as clean.
  Add relevant integration and golden tests as required.
- Delegate work with the quiet workspace aliases (`cargo qcheck`, `cargo qtest`,
  `cargo qclippy`, `cargo qdylint`, and `cargo qfmt`) while iterating. Use an
  underlying command only when a package-specific filter or diagnostic output
  is required. Run the full gate suite once at the end of each delegated task,
  never repeatedly on every iteration.
- Keep `dylint.toml` honest: a disabled perfectionist rule needs a comment
  stating the project convention it conflicts with.

For platform adapter changes, also prove the Android build still compiles:

```bash
ANDROID_NDK_ROOT="$HOME/Android/Sdk/ndk/30.0.16248370" \
  cargo ndk -t arm64-v8a check -p geodesic_android
```

Device behaviour (touch, IME, file dialogs, theme, lifecycle) is verified on the
tablet; see [maintenance.md](maintenance.md).
