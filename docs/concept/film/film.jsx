// Concept film: the real Excalidraw editor, driven by a clock instead of a person and an agent.
// window.seek(t) puts the board, the cursors and the call bar at second t.
import { Excalidraw, FONT_FAMILY, convertToExcalidrawElements } from "@excalidraw/excalidraw";
import "@excalidraw/excalidraw/index.css";
import { createRoot } from "react-dom/client";
import { useState } from "react";
import { flushSync } from "react-dom";
import film from "./timeline.json";

const YOU = { background: "#ffd8a8", stroke: "#c2255c" };
const AGENT = { background: "#d0bfff", stroke: "#4c8a0b" };
const { cues, lines, end } = film;

const clamp = (x) => Math.min(1, Math.max(0, x));
const ease = (x) => (x < 0.5 ? 4 * x ** 3 : 1 - (-2 * x + 2) ** 3 / 2);
const between = (t, from, to) => ease(clamp((t - from) / (to - from)));
const mix = (a, b, k) => a + (b - a) * k;

// ---- shapes ------------------------------------------------------------
// A box is dragged out from its corner and then labelled letter by letter, as a person does it.
const BOX = { w: 190, h: 92 };
const boxes = {
  api: { x: 150, y: 270, label: "API", bg: "#a5d8ff", at: cues.api },
  worker: { x: 560, y: 270, label: "Worker", bg: "#b2f2bb", at: cues.worker, moveAt: cues.move, moveTo: 900 },
  queue: { x: 525, y: 270, label: "Queue", bg: "#ffec99", at: cues.queue },
  urgent: { x: 525, y: 450, label: "Urgent", bg: "#ffec99", at: cues.urgent, cutAt: cues.cut },
};
const DRAG = 0.55;
const LETTER = 0.07;
const seeds = { api: 11, worker: 23, queue: 37, urgent: 41, direct: 53, a1: 59, a2: 61, retry: 67, ring: 71 };

const base = (id) => ({ id, seed: seeds[id] ?? 7, strokeColor: "#1e1e1e", roughness: 1, strokeWidth: 2 });

const boxAt = (id, t) => {
  const b = boxes[id];
  if (t < b.at) return [];
  if (b.cutAt && t > b.cutAt + 1.3) return [];
  const clock = b.cutAt ? Math.min(t, b.cutAt) : t;
  const k = between(clock, b.at, b.at + DRAG);
  const x = b.moveAt ? mix(b.x, b.moveTo, between(t, b.moveAt, b.moveAt + 0.9)) : b.x;
  const opacity = b.cutAt ? 100 * (1 - between(t, b.cutAt + 0.7, b.cutAt + 1.3)) : 100;
  const shape = {
    ...base(id), type: "rectangle", x, y: b.y, width: Math.max(4, BOX.w * k), height: Math.max(4, BOX.h * k),
    backgroundColor: b.bg, fillStyle: "solid", roundness: { type: 3 }, opacity,
  };
  const typed = b.label.slice(0, Math.max(0, Math.floor((clock - b.at - DRAG - 0.1) / LETTER)));
  if (!typed) return [shape];
  return [shape, text(`${id}-label`, typed, x + BOX.w / 2, b.y + BOX.h / 2, 28, { opacity })];
};

const pen = document.createElement("canvas").getContext("2d");
const widthOf = (value, size) => {
  pen.font = `${size}px Excalifont`;
  return Math.max(...value.split("\n").map((line) => pen.measureText(line).width));
};
const text = (id, value, cx, cy, size, more = {}) => {
  const width = widthOf(value, size) + 2;
  const height = size * 1.25 * value.split("\n").length;
  return {
    ...base(id), type: "text", text: value, x: cx - width / 2, y: cy - height / 2, width, height,
    fontSize: size, fontFamily: FONT_FAMILY.Excalifont, textAlign: "left", ...more,
  };
};
const typedText = (id, value, cx, cy, size, at, t, more) => {
  const shown = value.slice(0, Math.max(0, Math.floor((t - at) / 0.045)));
  if (!shown.trim()) return [];
  // Type from a fixed left edge, as a caret does, so the words do not slide.
  const left = cx - widthOf(value, size) / 2;
  return [{ ...text(id, shown, cx, cy, size, more), x: left, textAlign: "left" }];
};

const arrowAt = (id, t, at, from, to, more = {}) => {
  const k = between(t, at, at + 0.5);
  if (k <= 0.02) return [];
  return [{
    ...base(id), type: "arrow", x: from[0], y: from[1],
    points: [[0, 0], [(to[0] - from[0]) * k, (to[1] - from[1]) * k]], endArrowhead: "arrow", ...more,
  }];
};
// The retry arrow curves from the worker back to the queue, and grows along the curve.
const retryAt = (t) => {
  const k = between(t, cues.retry, cues.retry + 0.8);
  if (k <= 0.03) return [];
  const [ax, ay, bx, by] = [990, 262, 640, 262];
  const points = [];
  for (let i = 0; i <= 12; i++) {
    const u = (i / 12) * k;
    points.push([(bx - ax) * u, (by - ay) * u - 4 * 62 * u * (1 - u)]);
  }
  return [{ ...base("retry"), type: "arrow", x: ax, y: ay, points, endArrowhead: "arrow", strokeColor: "#e03131", roundness: { type: 2 } }];
};

// The person's own pen: a loose ring, drawn while they say "right here".
const RING = { x: 455, y: 316, rx: 66, ry: 52, dur: 1.0 };
const ringPoint = (u) => {
  const a = -Math.PI / 2 + u * Math.PI * 2.12;
  const wobble = 1 + 0.05 * Math.sin(a * 3 + 1) + 0.05 * u;
  return [RING.x + RING.rx * wobble * Math.cos(a), RING.y + RING.ry * wobble * Math.sin(a)];
};
const ringAt = (t) => {
  if (t < cues.ring || t > cues.queue + 1.1) return [];
  const k = clamp((t - cues.ring) / RING.dur);
  const n = Math.max(2, Math.round(70 * k));
  const origin = ringPoint(0);
  const points = Array.from({ length: n }, (_, i) => {
    const p = ringPoint((i / 69));
    return [p[0] - origin[0], p[1] - origin[1]];
  });
  return [{
    // The converter passes pen strokes through untouched, so this one needs every field.
    ...base("ring"), type: "freedraw", x: origin[0], y: origin[1], points, pressures: [], simulatePressure: true,
    width: Math.max(...points.map((p) => p[0])) - Math.min(...points.map((p) => p[0])),
    height: Math.max(...points.map((p) => p[1])) - Math.min(...points.map((p) => p[1])),
    angle: 0, backgroundColor: "transparent", fillStyle: "solid", strokeStyle: "solid", roundness: null, groupIds: [],
    frameId: null, index: null, boundElements: null, link: null, locked: false, isDeleted: false, updated: 1,
    version: n, versionNonce: n, lastCommittedPoint: null,
    strokeColor: "#c2255c", strokeWidth: 2, opacity: 100 * (1 - between(t, cues.queue + 0.6, cues.queue + 1.1)),
  }];
};

const sceneAt = (t) => {
  const directGone = between(t, cues.queue - 0.35, cues.queue);
  const skeleton = [
    ...boxAt("api", t),
    ...boxAt("worker", t),
    ...(directGone < 1
      ? arrowAt("direct", t, cues.direct, [350, 316], [550, 316], { opacity: 100 * (1 - directGone) })
      : []),
    ...ringAt(t),
    ...boxAt("queue", t),
    ...arrowAt("a1", t, cues.a1, [350, 316], [515, 316]),
    ...arrowAt("a2", t, cues.a2, [725, 316], [890, 316]),
    ...boxAt("urgent", t),
    ...retryAt(t),
    ...typedText("retry-label", "crashed? try again", 815, 168, 20, cues.retry + 0.7, t, { strokeColor: "#e03131" }),
    ...typedText("safe", "safe to run twice", 995, 392, 20, cues.safe, t, { strokeColor: "#1971c2" }),
    ...typedText("open", "how many tries?", 760, 492, 20, cues.open, t, { strokeColor: "#e8590c" }),
    ...typedText("three", "3 for now", 905, 492, 20, cues.three, t, { strokeColor: "#e8590c" }),
  ];
  return convertToExcalidrawElements(skeleton, { regenerateIds: false });
};

// ---- cursors -----------------------------------------------------------
// Each path is a list of [second, x, y]; a cursor glides between them and rests otherwise.
const corner = (id) => [boxes[id].x + BOX.w, boxes[id].y + BOX.h];
const drawBox = (id) => [
  [boxes[id].at - 0.35, boxes[id].x, boxes[id].y, 0.35],
  [boxes[id].at + DRAG, ...corner(id), DRAG],
];
const agentPath = [
  [0, 760, 560, 0],
  ...drawBox("api"),
  ...drawBox("worker"),
  [cues.direct - 0.05, 350, 316, 0.3],
  [cues.direct + 0.5, 550, 316, 0.5],
  [cues.direct + 1.4, 600, 430, 0.7],
  [cues.move - 0.05, 655, 330, 0.35],
  [cues.move + 0.9, 995, 330, 0.9],
  ...drawBox("queue"),
  [cues.a1 - 0.05, 350, 316, 0.3],
  [cues.a1 + 0.5, 515, 316, 0.5],
  [cues.a2 - 0.05, 725, 316, 0.3],
  [cues.a2 + 0.5, 890, 316, 0.5],
  [cues.a2 + 1.4, 800, 420, 0.7],
  [cues.urgent - 0.05, 525, 450, 0.35],
  [cues.cut, 683, 526, cues.cut - cues.urgent],
  [cues.retry - 0.05, 990, 262, 0.4],
  [cues.retry + 0.8, 640, 262, 0.8],
  [cues.retry + 1.1, 905, 190, 0.3],
  [cues.safe - 0.05, 920, 400, 0.5],
  [cues.safe + 0.9, 1085, 410, 0.9],
  [cues.open - 0.05, 700, 500, 0.6],
  [cues.open + 0.8, 850, 510, 0.8],
  [cues.three + 0.5, 960, 510, 0.5],
  // Reading it back, the agent points at each thing it names.
  [cues.backQueue, 620, 380, 0.7],
  [cues.backSafe, 1000, 425, 0.7],
  [cues.backDropped, 610, 490, 0.7],
  [cues.backOpen, 815, 525, 0.6],
];
const youPath = [
  [0, 420, 480, 0],
  [2.6, 380, 455, 1.2],
  [cues.ring - 0.05, ...ringPoint(0), 0.5],
  [cues.ring + RING.dur + 0.5, 330, 470, 0.45],
  [cues.stopYou + 1.6, 900, 440, 0.9],
  [cues.stopYou + 5, 1060, 520, 1.1],
  [cues.backQueue - 0.6, 420, 520, 1.2],
];
const cursorAt = (path, t) => {
  let [, x, y] = path[0];
  for (const [arrive, nx, ny, lasts] of path.slice(1)) {
    if (t < arrive - lasts) break;
    const k = between(t, arrive - lasts, arrive);
    x = mix(x, nx, k);
    y = mix(y, ny, k);
  }
  return { x, y };
};
const youAt = (t) =>
  t >= cues.ring && t <= cues.ring + RING.dur
    ? (([x, y]) => ({ x, y }))(ringPoint((t - cues.ring) / RING.dur))
    : cursorAt(youPath, t);

const speaking = (who, t) => lines.some((l) => l.who === who && t >= l.start && t <= l.stop);
const collaboratorsAt = (t) =>
  new Map([
    ["you", { id: "you", username: "You", color: YOU, pointer: { ...youAt(t), tool: "pointer" }, button: "up", isInCall: true, isSpeaking: speaking("you", t) }],
    ["claude", { id: "claude", username: "Claude", color: AGENT, pointer: { ...cursorAt(agentPath, t), tool: "pointer" }, button: "up", isInCall: true, isSpeaking: speaking("agent", t) }],
  ]);

// ---- the call bar and the notes ----------------------------------------
const clock = (t) => `${Math.floor(t / 60)}:${String(Math.floor(t % 60)).padStart(2, "0")}`;
const Bars = ({ on, t, color }) => (
  <span className="bars">
    {[0, 1, 2, 3].map((i) => (
      <i key={i} style={{ background: color, height: on ? 5 + 11 * Math.abs(Math.sin(t * 7 + i * 1.9) * Math.cos(t * 3.1 + i)) : 4 }} />
    ))}
  </span>
);
// Only the sentence being said, so the caption stays one or two lines.
const said = (l, t) => {
  const words = l.words.filter((w) => w.at <= t).map((w) => w.word);
  const from = words.slice(0, -1).findLastIndex((w) => /[.?!]$/.test(w));
  return words.slice(from + 1).join(" ");
};
const Caption = ({ t }) => {
  const live = lines.filter((l) => t >= l.start - 0.05 && t <= l.stop + 0.5).slice(-2);
  return (
    <div className="captions">
      {live.map((l) => (
        <p key={l.id}>
          <b style={{ color: l.who === "you" ? YOU.stroke : AGENT.stroke }}>{l.who === "you" ? "You" : "Claude"}</b>
          {said(l, t)}
          {l.cut && t >= l.stop ? " …" : ""}
        </p>
      ))}
    </div>
  );
};
const notes = [
  { at: cues.noteQueue, kind: "Decided", text: "Put a queue between the API and the worker" },
  { at: cues.noteDropped, kind: "Rejected", text: "A second queue for urgent jobs" },
  { at: cues.noteSafe, kind: "Decided", text: "Every job is safe to run twice" },
  { at: cues.open, kind: "Open", text: "How many tries before giving up?" },
  { at: cues.three + 0.6, kind: "Open", text: "Using 3 for now" },
];
const Notes = ({ t }) => (
  <aside className="notes">
    <h2>Notes</h2>
    {["Decided", "Rejected", "Open"].map((kind) => {
      const mine = notes.filter((n) => n.kind === kind && t >= n.at);
      return mine.length ? (
        <section key={kind} className={kind.toLowerCase()}>
          <h3>{kind}</h3>
          {mine.map((n) => (
            <p key={n.text} style={{ opacity: between(t, n.at, n.at + 0.4) }}>{n.text}</p>
          ))}
        </section>
      ) : null;
    })}
    {t < notes[0].at && <p className="empty">Decisions and open questions land here as you talk.</p>}
  </aside>
);
const Plan = ({ t }) => {
  const k = between(t, cues.plan, cues.plan + 0.45);
  if (k <= 0) return null;
  const show = (i) => ({ opacity: between(t, cues.plan + 0.5 + i * 0.4, cues.plan + 0.8 + i * 0.4) });
  return (
    <div className="plan" style={{ opacity: k, transform: `translateY(${(1 - k) * 16}px)` }}>
      <h2>Queue between the API and the worker</h2>
      <p style={show(0)}>Traffic spikes take the API down because it waits for the worker on every request.</p>
      <h3 style={show(1)}>What we're building</h3>
      <p style={show(1)}>The API puts a job in a queue and answers at once. The worker takes jobs when it's free. A job that crashes goes back in the queue, so every job must be safe to run twice.</p>
      <h3 style={show(2)}>Not doing</h3>
      <p style={show(2)}>A second queue for urgent jobs.</p>
      <h3 style={show(3)}>Still open</h3>
      <p style={show(3)}>How many tries before giving up. Three for now.</p>
      <h3 style={show(4)}>Architecture</h3>
      <pre style={show(4)}>{"api --> queue\nworker --> queue"}</pre>
    </div>
  );
};

let api;
let setNow;
const App = () => {
  const [t, set] = useState(0);
  setNow = set;
  return (
    <>
      <div className="board">
        <Excalidraw
          excalidrawAPI={(value) => (api = value)}
          isCollaborating
          initialData={{ appState: { viewBackgroundColor: "#ffffff", zoom: { value: 1 }, scrollX: 20, scrollY: 70 } }}
        />
      </div>
      <Notes t={t} />
      <Caption t={t} />
      <div className="call">
        <span className="dot" />
        <span className="time">{clock(t)}</span>
        <Bars on={speaking("you", t)} t={t} color={YOU.stroke} />
        <span>You</span>
        <Bars on={speaking("agent", t)} t={t} color={AGENT.stroke} />
        <span>Claude</span>
        <button type="button">Mute</button>
        <button type="button" className="hang">Hang up</button>
      </div>
      <Plan t={t} />
      <div className="tag">Concept video: scripted, not a live session</div>
    </>
  );
};
createRoot(document.getElementById("root")).render(<App />);

const frame = () => new Promise((done) => requestAnimationFrame(done));
window.ready = async () => {
  while (!api) await frame();
  await document.fonts.load("28px Excalifont");
  await document.fonts.load("28px Assistant");
};
window.seek = async (t) => {
  flushSync(() => setNow(t));
  api.updateScene({ elements: sceneAt(t), collaborators: collaboratorsAt(t) });
  await frame();
  await frame();
};
window.end = end;
