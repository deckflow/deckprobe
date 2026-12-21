import { copyFileSync, mkdirSync } from "node:fs";

// Both Node entry points select optional native packages from the CLI's table.
const here = new URL("../bin/", import.meta.url);
mkdirSync(here, { recursive: true });
copyFileSync(new URL("../../../cli/bin/platforms.js", import.meta.url), new URL("platforms.js", here));
