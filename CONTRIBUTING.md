# Contributing

This repository contains the buildable source code and packaging for DeckProbe.
Maintainers develop in a private workspace and promote reviewed, quality-gated
snapshots here; every promoted iteration has already passed the maintainers'
correctness and performance gate. Public contributors use normal branches and
pull requests in this repository.

## Engine, CLI and JavaScript SDK

For changes to the engine, CLI or JavaScript SDK, run the following checks.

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

## Browser demo

The [browser demo](demo/) runs on the public JavaScript package pinned in
`demo/package.json`. Use Node.js 24. Run `npm ci --ignore-scripts`, `npm run build`
and `npm test` from `demo/`. The build generates synthetic examples.
Keep generated files out of Git. Pull requests only check the demo.
After a change reaches main, verify a sample at the [live site](https://deckflow.github.io/deckprobe/).

## MCP server

For MCP-only changes, use Node.js 20 or later and run these checks from the
repository root. They use the engine installed from the MCP lockfile.

```sh
cd packages/mcp
npm ci
npm test
npm pack --dry-run --ignore-scripts
```

See the [MCP contribution guide](packages/mcp/CONTRIBUTING.md) for tool
contracts and release steps. The server uses its own `mcp-v*` tags. Keep the
`!mcp-v*` exclusion in the product release workflow when regenerating it.

## License

Contributions to [the MCP server](packages/mcp/LICENSE) and [the demo](demo/LICENSE) are covered by their respective MIT licenses.

Unless you explicitly state otherwise, contributions intentionally submitted
for inclusion elsewhere in DeckProbe are licensed under the [Apache License 2.0](LICENSE),
as described in Section 5 of that license.
