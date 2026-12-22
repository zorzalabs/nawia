import { defineConfig } from "vite";

export default defineConfig({
  // The page lives in a folder of GitHub Pages, so every path is relative.
  base: "./",
  build: {
    target: "es2022",
  },
  worker: { format: "es" },
  // The examples are in the folder above.
  server: { fs: { allow: [".."] } },
});
