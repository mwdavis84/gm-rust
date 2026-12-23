# Testing and benchmarks

## Offline checks

The [desktop tests](../src/app/tests.rs) inject an additional read-only implementation. The [HTTP tests](../crates/groupme/src/api/tests.rs) run the real GroupMe adapter against a local fixture with synthetic credentials. Neither requires a GroupMe account. Run the package commands for focused checks or the workspace command for the full suite.

```powershell
cargo test --locked -p local-service
cargo test --locked -p groupme-service
cargo test --locked -p CrabMe --no-default-features
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

[CI](../.github/workflows/ci.yml) checks formatting. On Windows it runs clippy, the workspace and local-only tests, a release build and standalone builds of `chat-service`, `local-service` and `groupme-service` (`cargo build --locked -p groupme-service --bins`). On Linux and macOS it runs clippy and the workspace tests. Building a crate on its own catches dependency features that only the workspace enables.

Sign-in tests cover `crabme://` callback parsing, HTTPS-only callback configuration, the hand-off between processes, the remembered token's lifecycle with a fake credential store and the automatic sign-out after repeated 401 responses. To check sign-in against GroupMe itself, use [oauth-check](windows.md#development-sign-in).

For visual checks, [regenerate the fixture screenshots](screenshots.md) and compare the same viewport and theme. For manual checks, try the [fixture walkthrough](guide.md).

## Windows integration tests

The optional media clipboard test replaces the system clipboard with a synthetic bitmap and then a two-frame GIF. Run `cargo test --locked -p CrabMe clipboard_round_trip -- --ignored` when it is safe to overwrite the clipboard. It checks that pasting into CrabMe preserves the GIF bytes.

The ignored Windows toast test sends a synthetic notification, checks its title, preview and avatar markup in notification history and removes the test entry. The optional credential store test saves, reads and deletes a test token in the current user's store, restoring any remembered sign-in. It never contacts GroupMe.

```powershell
cargo test --locked -p groupme-service keychain_round_trip -- --ignored
```

The sign-in hand-off tests run by default. They open a uniquely named per-user channel (a named pipe on Windows, a socket elsewhere) and never register the `crabme://` handler. One starts the test binary again as the second process, the way the browser starts CrabMe for a link.

To test the embedded player on Windows, run `./scripts/make-video-fixture.ps1` in Windows PowerShell from the repo root, then `cargo test -p CrabMe plays_pauses_and_seeks -- --ignored`. It uses a silent six-second color clip. The separate `desktop_camera_handoff_without_capture` test checks picker availability, file grants and cleanup without opening the camera.

## Responsiveness

Run `./scripts/check-ui.ps1` on a visible Windows desktop when changing these paths. It builds an optimized ui-bench binary with debug assertions and sample data enabled, runs the standard fixture and a larger case with 500 chat previews and 2,005 messages loaded in one conversation, and fails if any action exceeds 25 ms at the 95th percentile. This is a regression threshold for a roughly 60 Hz display. Compare like hardware, display settings and power mode. Use `-BudgetMs` to specify a threshold for another display.

The benchmark drives chat switches, alternating search and composer focus, incremental queries, sidebar scrolling and timeline scrolling through the normal update loop. Each scroll sequence includes a large scrollbar jump. It discards 40 warm-up frames and measures 48 samples per action. The metric is the time from dispatch until the event loop processes the next frame. Physical keyboard, mouse and display latency are outside that measurement. Run `cargo run --profile ui-bench -- --bench-ui --large` for the larger case alone. The most recent run writes `target/ui-benchmark.csv`.

See the [benchmark driver](../src/benchmark.rs) and [PowerShell runner](../scripts/check-ui.ps1) for the actions and thresholds.

### Video exports

On Windows, generate the six-second blue, green and red clip with Windows PowerShell using `scripts/make-video-fixture.ps1`. With [FFmpeg configured](features/video-export.md), run `cargo test --locked -p CrabMe synthetic_exports -- --ignored`. This checks GIF frame count, timing, dimensions, colors and size, a JPEG near the selection end, a rotated double-speed MP4 and unchanged input. Open `target/54-result.gif` in a second local GIF viewer. The loop should show one second of blue and about 1.5 seconds of green. Red is outside the selection. For a Windows UI capture use `cargo run --locked -- --local --preview --trim-test --export-gif`.
