import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { packageName, platforms } from "../bin/platforms.js";

const packageDirectory = resolve(fileURLToPath(new URL("..", import.meta.url)));
const repositoryRoot = resolve(packageDirectory, "../..");
const packageJson = JSON.parse(
  readFileSync(resolve(packageDirectory, "package.json"), "utf8"),
);
const cargoManifest = readFileSync(resolve(repositoryRoot, "Cargo.toml"), "utf8");
const workspaceVersion = cargoManifest.match(
  /\[workspace\.package\][\s\S]*?^version\s*=\s*"([^"]+)"/m,
)?.[1];

assert.ok(workspaceVersion, "Cargo workspace version is missing");
assert.equal(
  packageJson.version,
  workspaceVersion,
  "npm and Cargo workspace versions must match",
);

// The CLI launcher and the bounded Node backend run the native binary from
// per-platform optional dependencies. A version skew here resolves an old
// binary against a new wrapper, or nothing at all, so pin them to this
// package's exact version and check the matrix is complete.
const expected = platforms.map((platform) => packageName(platform)).sort();
const declared = Object.keys(packageJson.optionalDependencies ?? {}).sort();
assert.deepEqual(
  declared,
  expected,
  "optionalDependencies must list exactly the platform packages in bin/platforms.js",
);
for (const [name, range] of Object.entries(packageJson.optionalDependencies ?? {})) {
  assert.equal(
    range,
    packageJson.version,
    `${name} must be pinned to ${packageJson.version}, found ${range}`,
  );
}

console.log(
  `DeckProbe package versions agree: ${packageJson.version} ` +
    `(${declared.length} platform packages pinned)`,
);

const nodeRuntimeSource = readFileSync(resolve(repositoryRoot, 'packages/sdk/js/src/node-options.ts'), 'utf8');
assert.ok(nodeRuntimeSource.includes(`NODE_PACKAGE_VERSION = "${packageJson.version}"`), 'Node runtime error-envelope version must match the package');

const sdkDirectory = resolve(repositoryRoot, "packages/sdk/js");
const sdk = JSON.parse(readFileSync(resolve(sdkDirectory, "package.json"), "utf8"));
assert.equal(sdk.name, "@deckprobe/sdk");
assert.equal(sdk.repository.directory, "packages/sdk/js");
assert.equal(sdk.bin, undefined, "Only the CLI package owns the command");
assert.equal(packageJson.name, "deckprobe");
assert.equal(packageJson.repository.directory, "packages/cli");
assert.equal(sdk.version, workspaceVersion, "The SDK must match the native engine");
assert.deepEqual(sdk.optionalDependencies, packageJson.optionalDependencies);
assert.deepEqual(sdk.exports, packageJson.exports, "Keep compatibility imports in sync");
for (const [dir, pkg] of [[packageDirectory, packageJson], [sdkDirectory, sdk]]) {
  const locked = JSON.parse(readFileSync(resolve(dir, "package-lock.json"), "utf8"));
  for (const root of [locked, locked.packages[""]]) {
    assert.equal(root.name, pkg.name);
    assert.equal(root.version, pkg.version);
  }
}
