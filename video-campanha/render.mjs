// Renderiza index.html quadro a quadro no Edge headless e gera o MP4.
//
//   node render.mjs                     -> vídeo completo em saida/
//   node render.mjs --stills 1.2,4.5    -> só quadros avulsos (PNG) em build/stills/
//
// Cada quadro: window.seek(t) na página + captura de tela, enviada direto
// ao ffmpeg. Os efeitos sonoros vêm da lista window.SFX da própria página,
// sintetizados por sfx.py, e são juntados ao vídeo no final.

import { chromium } from "playwright-core";
import ffmpegPath from "ffmpeg-static";
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const raiz = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const stillsArg = args.includes("--stills") ? args[args.indexOf("--stills") + 1] : null;

const browser = await chromium.launch({ channel: "msedge", headless: true });
const page = await browser.newPage({ viewport: { width: 1920, height: 1080 }, deviceScaleFactor: 1 });
await page.goto(pathToFileURL(join(raiz, "index.html")).href);
await page.evaluate(() => window.pronto);
const { DURACAO, FPS, SFX } = await page.evaluate(() => ({ DURACAO: window.DURACAO, FPS: window.FPS, SFX: window.SFX }));

if (stillsArg) {
  const pasta = join(raiz, "build", "stills");
  mkdirSync(pasta, { recursive: true });
  for (const t of stillsArg.split(",").map(Number)) {
    await page.evaluate((t) => window.seek(t), t);
    const arq = join(pasta, `t${t.toFixed(2).padStart(5, "0")}.png`);
    await page.screenshot({ path: arq });
    console.log(arq);
  }
  await browser.close();
  process.exit(0);
}

mkdirSync(join(raiz, "saida"), { recursive: true });
const videoMudo = join(raiz, "build", "video-mudo.mp4");
const trilha = join(raiz, "build", "sfx.wav");
const final = join(raiz, "saida", "arquivoX-campanha.mp4");

// 1) Vídeo mudo, quadro a quadro.
const ff = spawn(ffmpegPath, [
  "-y", "-v", "error",
  "-f", "image2pipe", "-framerate", String(FPS), "-c:v", "png", "-i", "-",
  // Captura em RGB (PNG, sem perda) convertida para YUV com a matriz BT.709,
  // a padrão de vídeo HD, e marcada como tal.
  "-vf", "scale=out_color_matrix=bt709:out_range=tv",
  "-c:v", "libx264", "-preset", "slow", "-crf", "15", "-pix_fmt", "yuv420p",
  "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv",
  "-movflags", "+faststart", videoMudo,
], { stdio: ["pipe", "inherit", "inherit"] });

const total = Math.round(DURACAO * FPS);
const inicio = Date.now();
for (let f = 0; f < total; f++) {
  await page.evaluate((t) => window.seek(t), f / FPS);
  const buf = await page.screenshot({ type: "png" });
  if (!ff.stdin.write(buf)) await new Promise((r) => ff.stdin.once("drain", r));
  if (f % 60 === 0) console.log(`quadro ${f}/${total} (${((Date.now() - inicio) / 1000).toFixed(0)} s)`);
}
ff.stdin.end();
await new Promise((r, j) => ff.on("close", (c) => (c === 0 ? r() : j(new Error("ffmpeg falhou: " + c)))));
await browser.close();

// 2) Trilha de efeitos sonoros.
const cues = join(raiz, "build", "cues.json");
writeFileSync(cues, JSON.stringify({ duracao: DURACAO, eventos: SFX }, null, 1));
const py = spawnSync("python", [join(raiz, "sfx.py"), cues, trilha], { stdio: "inherit" });
if (py.status !== 0) throw new Error("sfx.py falhou");

// 3) Junta vídeo e áudio.
const mux = spawnSync(ffmpegPath, [
  "-y", "-v", "error", "-i", videoMudo, "-i", trilha,
  "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-shortest", "-movflags", "+faststart", final,
], { stdio: "inherit" });
if (mux.status !== 0) throw new Error("mux falhou");
console.log("pronto:", final);
