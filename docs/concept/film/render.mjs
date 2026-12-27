// usage: node render.mjs stills 5,12.5,30   or   node render.mjs film out.mp4
import { spawn } from "node:child_process";
import { createReadStream, existsSync, mkdirSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join } from "node:path";
import { chromium } from "playwright";

const [mode, arg] = process.argv.slice(2);
const FPS = 25;
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2" };
const roots = ["dist", ".", "node_modules/@excalidraw/excalidraw/dist/prod"];
const server = createServer((request, response) => {
  const path = decodeURIComponent(new URL(request.url, "http://x").pathname);
  const file = roots.map((root) => join(root, path === "/" ? "index.html" : path)).find((f) => existsSync(f));
  if (!file) return response.writeHead(404).end();
  response.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream" });
  createReadStream(file).pipe(response);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 810 }, deviceScaleFactor: mode === "film" ? 4 / 3 : 1 });
  page.on("console", (m) => m.type() === "error" && console.log("page:", m.text().slice(0, 300)));
  page.on("pageerror", (e) => console.log("page error:", e.message.slice(0, 400)));
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.evaluate(() => window.ready());
  if (mode === "stills") {
    mkdirSync("stills", { recursive: true });
    for (const t of arg.split(",").map(Number)) {
      await page.evaluate((s) => window.seek(s), t);
      await page.screenshot({ path: `stills/${t}.png` });
    }
  } else {
    const end = await page.evaluate(() => window.end);
    const ffmpeg = spawn(
      "ffmpeg",
      ["-y", "-loglevel", "error", "-f", "image2pipe", "-framerate", String(FPS), "-c:v", "mjpeg", "-i", "-", "-i", "mix.wav",
        "-c:v", "libx264", "-preset", "medium", "-crf", "20", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "160k", "-shortest", "-movflags", "+faststart", arg],
      { stdio: ["pipe", "inherit", "inherit"] },
    );
    const total = Math.round(end * FPS);
    const began = Date.now();
    for (let i = 0; i < total; i++) {
      await page.evaluate((s) => window.seek(s), i / FPS);
      const shot = await page.screenshot({ type: "jpeg", quality: 95 });
      if (!ffmpeg.stdin.write(shot)) await new Promise((done) => ffmpeg.stdin.once("drain", done));
      if (i % 500 === 0) console.log(`${i}/${total} ${Math.round((Date.now() - began) / 1000)}s`);
    }
    ffmpeg.stdin.end();
    await new Promise((done) => ffmpeg.on("close", done));
  }
} finally {
  await browser.close();
  server.close();
}
