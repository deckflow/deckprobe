# Contributing

This repository contains the buildable source code and packaging for DeckProbe.
Maintainers develop in a private workspace and promote reviewed, quality-gated
snapshots here; every promoted iteration has already passed the maintainers'
correctness and performance gate. Public contributors use normal branches and
pull requests in this repository.

Before opening a pull request, run:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --locked --release -p deckprobe   # the npm launcher tests wrap this binary
(cd packages/deckprobe-js && npm ci && npm run build && npx playwright install chromium && npm run test:public)
```

Treat every input document as untrusted: parsing code must stay within the
bounded read, decompression, and archive-entry budgets.

Never commit document samples or customer content, absolute local paths, build
outputs, passwords, or tokens.

## License

Unless you explicitly state otherwise, contributions intentionally submitted
for inclusion in DeckProbe are licensed under the [Apache License 2.0](LICENSE),
as described in Section 5 of that license.
