# icebreach

A single-player card game with full rules enforcement. In early development.

- `crates/engine`: the rules engine. No graphics, no input, no clock. It plays
  everything except runs: turns, economy, installing, rezzing, advancing and
  scoring.
- `docs/rules`: the rules model, and what each System Gateway card needs from the engine.

Run the checks with `cargo test`, `cargo clippy --all-targets` and `cargo fmt --check`.
