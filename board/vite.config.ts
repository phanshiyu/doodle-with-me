import { cp } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

const fonts = fileURLToPath(new URL("node_modules/@excalidraw/excalidraw/dist/prod/fonts", import.meta.url));

export default defineConfig({
  define: { "process.env.IS_PREACT": JSON.stringify("false") },
  build: { target: "es2023", assetsInlineLimit: 0, chunkSizeWarningLimit: 2000 },
  plugins: [
    {
      // Excalidraw fetches its fonts by URL. Serving them ourselves keeps the page off the internet.
      name: "excalidraw-fonts",
      apply: "build",
      async writeBundle(options) {
        await cp(fonts, `${options.dir ?? "dist"}/fonts`, { recursive: true });
      },
    },
  ],
  test: { include: ["src/**/*.test.ts"] },
});
