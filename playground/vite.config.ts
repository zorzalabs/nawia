import { defineConfig } from "vite";

export default defineConfig({
  // The page lives in a folder of GitHub Pages, so every path is relative.
  base: "./",
  // The install scripts are served next to the page, for a short address.
  publicDir: "../install",
  build: {
    target: "es2022",
    rollupOptions: {
      input: {
        main: "index.html",
        "gc-check": "gc-check.html",
      },
    },
  },
  worker: { format: "es" },
  // The examples are in the folder above.
  server: { fs: { allow: [".."] } },
});
