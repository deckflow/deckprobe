import { createRequire } from "node:module";

const manifest = createRequire(import.meta.url)("../package.json") as {
  name: string;
  version: string;
};

/** The name clients see in `initialize`; kept short because it prefixes every tool in some UIs. */
export const SERVER_NAME = "deckprobe";
export const SERVER_VERSION = manifest.version;
export const PACKAGE_NAME = manifest.name;
