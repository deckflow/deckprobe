# lopdf in DeckProbe

This is lopdf 0.48.0 from crates.io (upstream commit
`554d6f2c0a68f39feae3b8fdc19d43bfbdbd07b1`), MIT licensed. DeckProbe reads untrusted files, and
loading has to stop on time. That needs checks inside the parser, which the
published crate does not offer.

## Changes

- `src/meter.rs` counts parsed values, cross-reference entries and the bytes
  that are scanned, copied, decoded or decrypted, and looks at the clock every
  4096 units. It also counts the memory of values and copies. `with_limit` runs
  one load under such limits. The parser, the cross-reference code and the
  stream decoders report their work and stop when it runs out
  (`Error::Interrupted`). Any new loop over file data has to report its work
  before or while it runs, also when it fails.
- A cross-reference stream named by several revisions is read once.
- `Document::supplementary_xref` tells whether the newest section names a
  cross-reference stream, and whether that stream is readable.
- A stream that the cross-reference data uses as an object stream is read as one
  even without `/Type /ObjStm`.
- `Document::unread_objects` has the numbers of objects that could not be read.
  When two entries lead to objects with the same number, the object at the
  offset of its own entry wins. If that one is unreadable, no other object takes
  its place.
- Resolving one value reads at most 32 objects inside each other. A chain of
  stream lengths could overflow the stack.
- An `/Encrypt` dictionary written directly in the trailer works like a
  referenced one. An `/Encrypt` entry of `null` counts as absent.
- Offsets from the file are converted and added with checks, for 32-bit targets.
- `EncryptionState::encrypt_object_id` is public.
- `Cargo.toml` keeps only the features DeckProbe uses. The meter belongs to one
  thread, so `rayon` must stay off. Examples, tests and the README are left out.

## Updating

1. Replace `src/` with the new release and commit that alone.
2. Reapply the changes. `git log -p -- vendor/lopdf` shows them as one patch.
3. Copy `src/` into a checkout of the upstream tag and run
   `cargo test --no-default-features` there. Upstream's tests and sample files
   are not in this repository.
4. Run the DeckProbe tests. The limits are covered by
   `crates/deckprobe-format-pdf` and the CLI tests.
