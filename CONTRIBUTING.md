# Contributing to ffx

PRs and issues are welcome! `ffx` is intentionally small, fast, and easy to hack on.

## Architecture

- `src/units.rs` — Human size (`10MB`), timestamp (`1:20.5`, `90s`), bitrate, and speed (`4x`) parsers + `atempo` filter chaining.
- `src/probe.rs` — `ffprobe` JSON parser, `ffmpeg`/`ffprobe` binary discovery, `silencedetect` parser, and `doctor`.
- `src/planner.rs` — **Pure, deterministic command planner.** Converts `TaskSpec` + optional `MediaInfo` into an `ExecutionPlan` (steps, output path, flag explanations, warnings). Because it is pure, `--dry-run`, TUI live previews, and unit tests all share the exact same logic.
- `src/runner.rs` — Runs `ExecutionPlan`, parses `-progress pipe:1`, drives progress callbacks, cleans up temp 2-pass/concat files via RAII guard, and handles graceful cancellation.
- `src/cli.rs` / `src/main.rs` / `src/output.rs` — `clap` CLI, pretty terminal output, and strict `--json` output.
- `src/tui/` — `ratatui` interactive wizard (`app.rs` state machine, `ui.rs` renderer, `mod.rs` event loop).

## Local Development

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

## Adding a New Command

1. Add a `TaskSpec` variant and pure `plan_*` function in `src/planner.rs`.
2. Wire CLI flags in `src/cli.rs` and `src/main.rs`.
3. Optionally expose it in `ActionKind` in `src/tui/app.rs`.
4. Add unit/integration tests in `src/planner.rs` and `tests/cli_tests.rs`.
