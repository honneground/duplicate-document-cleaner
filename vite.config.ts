import path from "node:path";
import { defineConfig } from "vite";

export default defineConfig({
  base: "./",
  resolve: {
    alias: {
      "@cleaner-core": path.resolve(__dirname, "./core/ui/src"),
    },
    dedupe: ["react", "react-dom"],
  },
  server: {
    fs: {
      allow: [path.resolve(__dirname, ".")],
    },
  },
});
