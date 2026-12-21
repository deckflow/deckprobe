import { defineConfig } from "vite";

export default defineConfig({
  // Served from https://deckflow.github.io/deckprobe/ (Pages on deckflow/deckprobe).
  // Without this base the build emits root-absolute /assets/... URLs that 404
  // under the project path. It also feeds import.meta.env.BASE_URL for samples.
  base: "/deckprobe/",

  optimizeDeps: {
    // The WASM glue locates its binary with `new URL("deckprobe_wasm_bg.wasm",
    // import.meta.url)`. Dev-mode pre-bundling rewrites the module into
    // .vite/deps/ and that reference stops resolving, so the request falls
    // through to the HTML fallback and instantiate() chokes on "<!do…".
    // Production is unaffected (Rollup resolves the asset), so excluding the
    // package here is what keeps `npm run dev` usable.
    exclude: ["deckprobe"],
  },
});
