import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: ["tests/**/*.test.ts"],
    // Spawning the engine, and the end-to-end case spawning the whole server,
    // is slower than a pure unit test but still well under this.
    testTimeout: 30_000,
    hookTimeout: 30_000,
  },
});
