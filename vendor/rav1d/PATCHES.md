# Patched `rav1d` 1.1.0 (vendored)

This directory vendors the crates.io `rav1d` 1.1.0 source (BSD-2-Clause, `COPYING`).
It is wired through the workspace `[patch.crates-io]` entry so release and fuzz builds
use the same audited source without upgrading external decoder crates.

## Carried patches

1. **Error path panic** — backport of upstream commit
   `6c6f463785a546dea18fd9ca0f14634c2ee0557c` (`frame_hdr may be None after
   rav1d_decode_frame_exit`, memorysafety/rav1d#1497/#1503):
   `src/decode.rs` `on_error` uses `frame_hdr.as_ref().is_some_and(|h| h.refresh_context != 0)`
   instead of unwrapping a header already taken by `rav1d_decode_frame_exit`.
2. **96-byte picture leak** — local fix for memorysafety/rav1d#1522:
   `dav1d_picture_unref` and failed `dav1d_get_picture` write `Dav1dPicture::default()`
   instead of converting a default `Rav1dPicture` (whose `itut_t35: Arc<...>` allocates
   a fresh empty Arc on every `Default` call) back into the C struct.

Source integrity: all files outside the two patches match the crates.io rav1d 1.1.0
archive (Cargo.lock checksum before vendoring:
`1932f060d5e7bd49dc9f8b272c1dc5e9ce0ffe141c28be900265d3989b36c9ed`). Both the
main workspace and the standalone `fuzz/` workspace patch `rav1d` to this directory
(`Cargo.toml` and `fuzz/Cargo.toml`) so release and fuzz builds share the fixes.
