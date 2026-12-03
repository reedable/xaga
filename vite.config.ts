import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, relative } from "node:path";

export default defineConfig({
  plugins: [
    react(),
    {
      name: "distribution-package-inventory",
      generateBundle(_options, bundle) {
        const packages = new Set<string>();
        const locked = JSON.parse(
          readFileSync("package-lock.json", "utf8")
        ).packages;
        for (const chunk of Object.values(bundle)) {
          if (chunk.type !== "chunk") continue;
          for (const id of Object.keys(chunk.modules)) {
            const clean = id.replace(/^\0/, "").split("?")[0];
            if (!clean.includes("/node_modules/")) continue;
            let directory = dirname(clean);
            while (!locked[relative(process.cwd(), directory)]) {
              const parent = dirname(directory);
              if (parent === directory) throw new Error(`No package for ${id}`);
              directory = parent;
            }
            packages.add(relative(process.cwd(), directory));
          }
        }
        mkdirSync("target/compliance", { recursive: true });
        writeFileSync(
          "target/compliance/frontend.json",
          JSON.stringify({ packages: [...packages].sort() }, null, 2) + "\n"
        );
      },
    },
  ],
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    rolldownOptions: {
      input: ["index.html", "article_processor.html"],
    },
  },
  clearScreen: false,
});
