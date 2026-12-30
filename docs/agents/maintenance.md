# Maintenance

How to build, test, run, and package Geodesic on the development machine,
including the Android tablet target.

## Toolchains

| Tool | Version / location | Notes |
| --- | --- | --- |
| Rust | stable, edition 2024 | `x86_64-unknown-linux-gnu` plus `aarch64-linux-android` |
| JDK | 21, `/usr/lib/jvm/java-21-openjdk` | Gradle 8.6 does not support newer JDKs such as 27 |
| Android SDK | `$HOME/Android/Sdk` | platforms 34 and 37.2; build-tools 34.0.0 and 37.0.0 |
| Android NDK | `$HOME/Android/Sdk/ndk/30.0.16248370` | r30 |
| cargo-ndk | 4.1.2 | installed with `cargo install cargo-ndk` |
| adb / udev | `android-tools`, `android-udev` packages | device access without root |

Export for Android work:

```bash
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_NDK_ROOT="$ANDROID_HOME/ndk/30.0.16248370"
export JAVA_HOME=/usr/lib/jvm/java-21-openjdk
```

`scripts/android.sh` sets these defaults itself.

## Desktop commands

```bash
cargo qfmt
cargo qcheck
cargo qclippy
cargo qtest
cargo qdylint
cargo run -p geodesic_gui
cargo run -p geodesic_gui --features mobile
cargo run -p geodesic_cli -- --help
```

GUI tests run headless. `render_tests::capture_canvas_paths` is ignored because
it needs a display and GPU.

The project-local `.cargo/config.toml` defines the `q*` aliases above. They are
the required commands for ordinary agent iteration: successful Cargo progress
stays quiet and failures remain visible. `qtest` may still print the test
harness summary because Cargo aliases cannot redirect process output. Use the
underlying command only when a package-specific filter or diagnostic output is
required.

## Linux system package

`bash scripts/package-linux.sh NEW_DIRECTORY` builds the desktop GUI and CLI
together with the current Rust toolchain and lockfile. It requires `readelf`,
`patchelf`, `ldd`, `python3`, and `realpath`, and refuses to overwrite an existing
destination. A relative destination is resolved from the invoking directory.
`CARGO_BUILD_TARGET` and `RUSTC_WORKSPACE_WRAPPER` are rejected, and Cargo's reported artifact paths are checked
to reject non-default targets selected by Cargo configuration. It explicitly
selects dynamic linking for each executable through a workspace compiler wrapper
while building both in a single Cargo invocation with unified dependency features.
The destination is a filesystem tree containing
`usr/bin/geodesic_gui`, `usr/bin/geodesic_cli`, the common
`usr/lib/geodesic/libgeodesic_desktop_shared.so`, the matching Rust
standard-library dylib, application assets under `usr/share/geodesic/assets`,
the freedesktop desktop entry, the generated scalable launcher icon, and
`usr/share/licenses/geodesic/LICENSE`. The icon is rendered from
`assets/main.geodesic.lisp` through the same SVG export path used by the
Android launcher build. The executable RPATH points from `usr/bin` to
`usr/lib/geodesic`, and the application discovers assets from
`usr/share/geodesic/assets`.

The shared library and executables are one release unit: Rust's ABI is not
stable across independently built versions. Rebuild and replace them together,
including the matching Rust standard library. System libraries, including glibc,
remain external and the build host determines their minimum compatible versions.
This workflow is Linux-only; macOS and Windows packaging is not yet provided.
The directory is a local staging artifact, not a redistribution approval:
the external ETC archive's redistribution rights are still unverified.

To create one distribution directory containing both platform artifacts, run:

```bash
bash scripts/release.sh NEW_DIRECTORY
```

The script derives the version from the workspace, verifies that Android's
`versionName` matches it, creates
`geodesic-VERSION-linux-x86_64.tar.gz`, builds and signs the arm64 release APK,
and writes `SHA256SUMS` plus `RELEASE-MANIFEST.txt`. The Linux archive contains
a filesystem tree rooted at `/usr`, so install it with
`sudo tar -xzf geodesic-VERSION-linux-x86_64.tar.gz -C /`. The Android APK
bundles the license as an asset. The default keystore path is
`~/.android/geodesic-release.jks`; set
`ANDROID_KEYSTORE` to override it and
provide `ANDROID_KEY_ALIAS`, `ANDROID_KEYSTORE_PASSWORD`, and
`ANDROID_KEY_PASSWORD` through the environment. Use
`bash scripts/release.sh --debug-android NEW_DIRECTORY` only when a debug APK
is intentionally required. The destination must not already exist.

## Dylint

`cargo qdylint` runs the perfectionist lints configured in
`dylint.toml`. It uses a pinned nightly rustc driver rather than the stable
toolchain, so its artifacts live in a separate Cargo cache and the first run
compiles the workspace again; later runs are incremental. Install the tools
once:

```bash
cargo install cargo-dylint dylint-link
```

### Perfectionist suppressions

The `perfectionist` lint namespace is registered only when Dylint builds the
crate with its nightly driver. Stable `rustc` must therefore see these
attributes through `cfg_attr`; registering the tool unconditionally would fail
ordinary Cargo checks.

Every crate root that uses a `perfectionist` attribute must declare the tool
under the same condition:

```rust
#![cfg_attr(dylint_lib = "perfectionist", feature(register_tool))]
#![cfg_attr(dylint_lib = "perfectionist", register_tool(perfectionist))]
```

Use `expect` for a known, intentional finding that should become visible again
if the code no longer triggers the lint:

```rust
#[cfg_attr(
    dylint_lib = "perfectionist",
    expect(perfectionist::some_lint, reason = "project convention")
)]
fn example() {}
```

Use `allow` when the exception is deliberately broader or conditional and the
lint is not expected to become stale:

```rust
#[cfg_attr(
    dylint_lib = "perfectionist",
    allow(perfectionist::some_lint, reason = "project convention")
)]
fn example() {}
```

The workspace `unexpected_cfgs` check-cfg declaration recognizes
`dylint_lib = "perfectionist"` during stable checks. Prefer the narrowest
attribute and state the concrete project convention in its `reason`. Disable a
rule globally in `dylint.toml` only when it is unsuitable throughout the
workspace; global disables require a comment describing that convention.

## Unified quality gate

Run the complete host-side Rust and Android cross-check gate serially from any
directory:

```bash
scripts/quality-gate.sh
```

The script runs Rust formatting, Clippy, workspace tests, Dylint, Android Java
debug unit tests (including Java compilation), and the arm64/API 26
`cargo ndk check`. It keeps the default `rustc-wrapper` and network settings,
and does not use offline mode. It deliberately invokes the underlying Cargo
commands instead of the quiet `q*` aliases so warnings can be counted and
reported. By default it prints phase summaries and all warnings or errors; set
`QUALITY_GATE_VERBOSE=1` to show raw command output.
Any Clippy or Dylint warning makes the gate fail and prints an explicit warning
cleanup instruction, even when the underlying command exits zero. Failures
print the complete log for the failed phase.

For local automatic fixes, run:

```bash
scripts/quality-fix.sh
```

This applies rustfmt, machine-applicable Clippy suggestions and supported
Dylint suggestions, then prints the working-tree changes. It never commits or
discards files. Pass `--verify` to run the complete quality gate after applying
the fixes. The quality gate itself remains check-only.

This gate does not verify a physical device, SAF provider behavior, APK
installation, release signing, or release packaging. Those remain separate
device and release checks.

## Release verification status

The recent host-side changes have regression coverage for:

- Recovery v2: snapshots filter clean documents and retain dirty, pending, or
  invalid work, including bound desktop paths and Android URIs.
- `TangentAtPoint` construction and persisted `Tangency` marks.
- Higher-contrast dark-theme weak text.
- Selection and tool halos being painted beneath their base objects.
- Touch-mode command completion, document tab reordering, and mobile feature
  selection independently of platform file and lifecycle adapters.
- Rotation and dilation center validation, deletion dependencies, and
  dependency-ordered project serialization.

These checks do not verify GPU completion or rendering on an Android physical
device. Android touch, IME, SAF, lifecycle, and real-device GPU behavior remain
unverified for release, even when the host-side quality gate passes. The
external ETC archive's redistribution rights also remain unconfirmed; a
successful build or package is not redistribution approval.

## Performance

The reproducible Linux measurement inputs, stage probes, quiet-window runner,
and profiler instructions live in
[`scripts/performance/`](../../scripts/performance/README.md). Run builds,
tests, benchmarks, and profilers serially; see the recorded investigation for
the limits of background-load checks and GUI/Android coverage.

## Android build

The Gradle project lives in `android/`; the Rust entry point is the
`geodesic_android` cdylib crate.

```bash
# 1. Rust shared library into android/app/src/main/jniLibs/arm64-v8a
ANDROID_NDK_ROOT="$HOME/Android/Sdk/ndk/30.0.16248370" \
  cargo ndk -t arm64-v8a -P 26 \
  -o android/app/src/main/jniLibs \
  build -p geodesic_android --release --link-libcxx-shared

# 2. APK
cd android
JAVA_HOME=/usr/lib/jvm/java-21-openjdk ANDROID_HOME="$HOME/Android/Sdk" \
  ./gradlew :app:assembleDebug --console=plain
cd ..

# 3. Install and launch
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n org.geodesic.app/.MainActivity
```

`scripts/android.sh` wraps these as `build`, `verify`, `install`, `run`, and
`log`.

Notes:

- `-P 26` must match the manifest `minSdk 26`; lower API levels lack AAudio
  symbols.
- Strip the cdylib with the NDK `llvm-strip` before packaging. Gradle cannot
  strip this ABI and the unstripped library is about 150 MB.
- `android/app/build.gradle` uses `packagingOptions.jniLibs.useLegacyPackaging`
  because the project currently uses AGP 8.4.0 with Gradle 8.6. This compresses
  native libraries instead of leaving large alignment gaps between uncompressed
  ZIP entries. The official 16 KiB page-size guidance requires AGP 8.5.1 or
  newer for automatic 16 KiB ZIP alignment of uncompressed libraries; AGP 8.5
  requires Gradle 8.7. The current wrapper/cache and network setup do not make
  that upgrade a smaller, reproducible change. The compressed-library fallback
  avoids the APK padding and remains compatible with 16 KiB devices, while
  requiring extraction to installed storage and potentially adding startup
  overhead.
- The native ELF is linked with `0x4000` `PT_LOAD` alignment by NDK r30. Run
  `scripts/android.sh verify` after a build to print native ZIP entries and
  verify the APK with `zipalign -c -P 16 -v 4` and `apksigner verify --verbose`.
  The current debug APK contains only `arm64-v8a` and is debug-signed.
- `android-game-activity` is enabled only for the Android target in
  `geodesic_android`. Every `bevy` dependency in the workspace must use
  `default-features = false`, because Cargo unifies features across the graph;
  one default-featured declaration re-enables 3D and audio everywhere.
- The launcher icon is generated by `geodesic_android/build.rs` from
  `assets/main.geodesic.lisp` into `crates/geodesic_android/generated/res`
  (gitignored) and consumed through Gradle `res.srcDirs`.
- The soft keyboard is not handled with `adjustResize`: the manifest uses
  `adjustNothing`, `MainActivity` forwards the IME inset in dp to Rust, and the
  command bar pads itself by it. winit emits no Android IME events, so
  `MainActivity` overrides GameActivity's `stateChanged` editor callback,
  reduces the editor state to appended text and backspaces, and sends them over
  JNI; Rust injects them as `EguiInputEvent`s. Every focused egui `TextEdit`
  mirrors its text into the IME editor through one helper, and the keyboard
  follows text-input focus. Touch-only controls appear only when
  `UiPlatform::touch` is set.
- Back presses go through one `OnBackPressedCallback`: on Android 13+ with
  `enableOnBackInvokedCallback` the manifest routes predictive back to it, and
  older releases use the legacy callback. `dispatchKeyEvent` intercepts the
  hardware back key first (hiding the IME when it is visible) because
  GameActivity's input connection would otherwise consume it. Rust decides the
  action: dismiss the command completion, close the command bar, close a
  context menu or dialog, then protect the document and move the task to the
  background.
- `MainActivity` reports pause and stop before the native event loop suspends.
  The Bevy update writes dirty workspace snapshots periodically and on lifecycle
  requests to numbered files below the private `files/recovery/` directory,
  without writing any original document. Legacy
  `cache/recovery.workspace.json` and `cache/recovery.geodesic.lisp` remain
  separate migration sources. Every write is synced and atomically renamed;
  unreadable and dismissed copies remain on disk, while a discard marker
  prevents them from reappearing. Recovery does not persist undo/redo history,
  but retains each recovered document's desktop path or Android URI: ordinary
  Save writes directly to that bound location, while documents without a
  retained location (including legacy copies) ask for a destination. A bounded
  lifecycle wait is best effort: process death before a GUI update, force-stop,
  and power loss can still lose edits. Device behavior remains unverified.

## Running on the tablet

```bash
adb devices
adb shell getprop ro.product.cpu.abi   # arm64-v8a
adb logcat -s geodesic:V bevy:V wgpu:W AndroidRuntime:E
adb exec-out screencap -p > /tmp/opencode/shot.png
```

The app id is `org.geodesic.app` and the activity is
`org.geodesic.app/.MainActivity`. The tablet commands above use a debug-signed
APK; the release workflow requires the signing configuration described above.

The compressed-JNI packaging build produced a debug APK of 45,527,150 bytes
from the 174,083,570-byte baseline. The native entries are deflated:
`libgeodesic_android.so` is 37,005,934 compressed bytes (96,986,368 bytes
uncompressed), and `libc++_shared.so` is 2,733,832 compressed bytes
(9,485,032 bytes uncompressed). This removes the baseline's roughly 61 MB of
ZIP padding and reduces the APK by 128,556,420 bytes. It does not measure
installed extraction storage or startup time.

## Environment quirks

- `services.gradle.org` redirects to GitHub releases, which time out on this
  network. The Gradle 8.6 distribution was bootstrapped from
  `https://mirrors.cloud.tencent.com/gradle/gradle-8.6-bin.zip` into the wrapper
  cache (`~/.gradle/wrapper/dists/gradle-8.6-bin/afr5mpiioh2wthjmwnkmdsd5w`). If
  the cache is cleared, do that again instead of changing the committed wrapper
  URL.
- `dl.google.com` and Maven Central are reachable; `maven.google.com` can be
  flaky.
- Do not run two `cargo` builds against the same target directory at once (for
  example from parallel agents); they serialize on Cargo's lock or fail.
- OpenCode's `execute` Code Mode currently fails under the managed Node 22
  runtime (missing `Float16Array`); call tools directly until the runtime is
  upgraded.

## Disk hygiene

`target/` grows quickly, especially with several feature sets and targets.

```bash
cargo clean --profile dev                   # desktop dev/test artifacts
cargo clean --target aarch64-linux-android  # Android artifacts only
cargo clean -p <crate>
```

Keep `target/aarch64-linux-android` while iterating on the tablet; it turns
Android rebuilds from tens of minutes into seconds. `android/app/build` and
`crates/geodesic_android/generated` are disposable.

## Git conventions

- Conventional prefixes: `feat:`, `fix:`, `build:`, `refactor:`, `docs:`,
  `test:`, `chore:`, optionally with a scope such as `feat(canvas):`.
- One logical change per commit; commit only verified slices.
- Never commit `target/`, `jniLibs`, generated Android resources, or APKs.
- Do not push without explicit permission.

## Assets and attribution

Every external asset (fonts, images, language files) is recorded in
`assets/ASSET_MANIFEST.md` with its source, license, and checksum. Generated
assets, such as the launcher icon, are not external and stay out of the
manifest.
