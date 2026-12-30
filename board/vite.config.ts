import { cp } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";

const fonts = fileURLToPath(new URL("node_modules/@excalidraw/excalidraw/dist/prod/fonts", import.meta.url));

// Excalidraw lists a CDN after our own copy of each font, and the browser objects to the listing
// itself under the page's policy. This points that second address back at the page.
function noFontCdn(): Plugin {
  const cdn = /`https:\/\/esm\.sh\/\$\{[^`]*`[^`]*`[^`]*\}\/dist\/prod\/`/;
  let found = false;
  return {
    name: "excalidraw-no-font-cdn",
    apply: "build",
    transform(code) {
      if (!cdn.test(code)) return undefined;
      found = true;
      return { code: code.replace(cdn, 'window.location.origin+"/"'), map: null };
    },
    buildEnd() {
      if (!found) this.error("Excalidraw's font fallback moved. Update noFontCdn in vite.config.ts.");
    },
  };
}

export default defineConfig({
  define: { "process.env.IS_PREACT": JSON.stringify("false") },
  build: {
    target: "es2023",
    assetsInlineLimit: 0,
    chunkSizeWarningLimit: 2000, // Excalidraw is one 1.3 MB chunk, and the page loads from this computer.
  },
  plugins: [
    noFontCdn(),
    {
      // Excalidraw fetches its fonts by URL. Serving them ourselves keeps the page off the internet.
      name: "excalidraw-fonts",
      apply: "build",
      async writeBundle(options) {
        // Xiaolai, for Chinese handwriting, is more than half of the app by itself. Without it
        // Chinese shows in a system font.
        await cp(fonts, `${options.dir ?? "dist"}/fonts`, {
          recursive: true,
          filter: (from) => !from.startsWith(`${fonts}/Xiaolai`),
        });
      },
    },
  ],
  test: { include: ["src/**/*.test.ts"] },
});
