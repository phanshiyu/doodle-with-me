// Lays the voiced lines on a clock, ties each stroke to the word it goes with, and mixes the sound.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

const voiced = JSON.parse(readFileSync("voice/voiced.json", "utf8"));
// Pause before the agent answers: 1.5 s for its first sentence (measured on Sonnet and Opus),
// 0.2 s to hear that the person has finished and 0.2 s to start the voice (both from an earlier voice project).
const REPLY = 1.9;
const lines = [];
const at = {};
const put = (id, start, more = {}) => {
  const clip = voiced[id];
  const script = clip.text.split(/\s+/);
  const words = clip.sentences.flatMap((s) => {
    const list = script.splice(0, s.words);
    return list.map((word, i) => ({ word, at: start + (s.times?.[i] ?? s.start + ((s.end - s.start) * i) / list.length) }));
  });
  const stop = more.stop ?? start + clip.sentences.at(-1).end;
  lines.push({ id, who: clip.who, start, stop, cut: Boolean(more.stop), words: words.filter((w) => w.at < stop) });
  at[id] = { start, stop, words };
  return stop;
};
const word = (id, text, nth = 0) => {
  const hits = at[id].words.filter((w) => w.word.toLowerCase().replace(/[^a-z']/g, "") === text);
  if (!hits[nth]) throw new Error(`${id} has no word ${text} #${nth}`);
  return hits[nth].at;
};

let t = put("p1", 1.2);
t = put("a1", t + REPLY);
t = put("p2", t + 0.5);
t = put("a2", t + REPLY);
t = put("a3", t + 0.35);
// The person cuts in; the voice and the pen stop together a third of a second later.
const stopYou = word("a3", "urgent") - 0.25;
const cut = stopYou + 0.35;
at.a3.stop = cut;
Object.assign(lines.at(-1), { stop: cut, cut: true, words: at.a3.words.filter((w) => w.at < cut) });
t = put("p3", stopYou);
t = put("a4", t + REPLY);
put("p4", word("a4", "again") + 0.35);
t = put("a5", t + 0.4);
t = put("p5", t + 0.9);
t = put("a6", t + REPLY);
t = put("p6", t + 0.7);
t = put("a7", t + REPLY);
t = put("p7", t + 0.5);

const cues = {
  api: word("a1", "api") - 0.35,
  worker: word("a1", "worker") - 0.35,
  direct: word("a1", "arrow") - 0.5,
  ring: word("p2", "right"),
  move: word("a2", "move"),
  queue: at.a2.stop + 0.1,
  a1: word("a3", "drops") + 0.15,
  a2: word("a3", "picks"),
  urgent: cut - 0.36,
  stopYou,
  cut,
  retry: word("a4", "back") - 0.2,
  safe: word("a4", "safe"),
  open: word("a5", "tries") - 0.3,
  noteQueue: at.a2.start + 0.8,
  noteSafe: word("a4", "twice") + 0.6,
  noteDropped: word("a7", "dropped"),
  three: word("a6", "three"),
  backQueue: word("a7", "queue"),
  backSafe: word("a7", "safe"),
  backDropped: word("a7", "dropped"),
  backOpen: word("a7", "retries"),
  plan: at.p7.stop + REPLY,
};
const end = cues.plan + 6;
writeFileSync("timeline.json", JSON.stringify({ cues, lines, end }, null, 1));

const inputs = lines.flatMap((l) => ["-i", `voice/${l.id}.flac`]);
const parts = lines.map((l, i) => {
  const cutAt = l.cut ? `atrim=0:${l.stop - l.start},afade=t=out:st=${l.stop - l.start - 0.04}:d=0.04,` : "";
  const level = l.id === "p4" ? "volume=-6dB," : "";
  return `[${i}:a]aresample=48000,aformat=channel_layouts=mono,loudnorm=I=-18:TP=-2,aresample=48000,${cutAt}${level}adelay=${Math.round(l.start * 1000)}:all=1[v${i}]`;
});
const mix = `${lines.map((_, i) => `[v${i}]`).join("")}amix=inputs=${lines.length}:normalize=0,alimiter=limit=0.84:level=false,apad=whole_dur=${end}[out]`;
execFileSync("ffmpeg", ["-y", "-loglevel", "error", ...inputs, "-filter_complex", [...parts, mix].join(";"), "-map", "[out]", "-t", String(end), "mix.wav"]);
for (const l of lines) console.log(l.start.toFixed(2), l.stop.toFixed(2), l.id, l.words.map((w) => w.word).join(" "));
console.log("end", end.toFixed(1), JSON.stringify(cues));
