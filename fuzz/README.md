# rv-image fuzz workspace (BL-009)

Standalone `cargo-fuzz` workspace for the v0.2.0 pure-Rust decoders. It is intentionally
excluded from the main Cargo workspace (empty `[workspace]` table in `Cargo.toml`) so the
regular `cargo test --workspace` / `local-check.ps1` gates are unaffected.

Targets:

- `decode_bytes`: drives `rv_image::decode_bytes` across every `FormatKind` declaration
  (including `None` sniffing) and checks RGBA invariants on successful decodes.
- `probe_header`: drives `rv_image::codecs::CodecRegistry::probe_dimensions` for every
  `FormatKind` and checks the dimension/resource limits.

Run on Linux/WSL2 (`ubuntu_dev`) with nightly + `cargo-fuzz`:

```sh
cd fuzz
cargo +nightly fuzz run decode_bytes -- -max_total_time=60
cargo +nightly fuzz run probe_header -- -max_total_time=60
```

The `corpus/decode_bytes` and `corpus/probe_header` directories contain small seed files
copied from `crates/rv-image/tests/fixtures/good/` and `bad/` for smoke coverage.

Both the main workspace and this standalone fuzz workspace patch `rav1d` to
`../vendor/rav1d` (see `vendor/rav1d/PATCHES.md`) so AVIF fuzzing exercises the same
backported error-path and picture-unref leak fixes as the release binary.
