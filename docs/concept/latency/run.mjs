// Throwaway: time from "the person's words are ready" to "the agent's first sentence is ready".
// usage: node run.mjs <tools|stream|stop> <model> [effort]
import { spawn } from "node:child_process";
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const [mode, model, effort = "low"] = process.argv.slice(2);
const log = join(here, `log-${mode}-${model}-${effort}.jsonl`);
rmSync(log, { force: true });

const LINES = [
  "Hey, can you hear me okay?",
  "I want to add a queue between the API and the worker. What do you think?",
  "Hmm, why not just call the worker directly?",
  "Okay, draw it for me then.",
  "What happens if the worker crashes halfway through a job?",
  "Right. And where would we keep the retries?",
];
const STYLE =
  "You are on a live voice call with a developer, sharing a whiteboard. Speak like a person on the phone: one or two short sentences, no code, no paths, no markdown. " +
  "Use draw for boxes and keep talking while you draw.";
const TOOL_STYLE = `${STYLE} The person hears only what you pass to say. Loop: call listen, answer with say (one sentence per call), then listen again, until they hang up.`;

const names = mode === "tools" ? ["listen", "say", "draw"] : ["draw"];
const mcp = {
  mcpServers: {
    board: {
      command: process.execPath,
      args: [join(here, "mcp.mjs")],
      env: { WB_LOG: log, WB_TOOLS: names.join(","), WB_LINES: JSON.stringify(LINES) },
    },
  },
};
const child = spawn(
  "claude",
  [
    "-p", "--verbose", "--model", model, "--effort", effort,
    "--input-format", "stream-json", "--output-format", "stream-json", "--include-partial-messages",
    "--no-session-persistence", "--strict-mcp-config", "--mcp-config", JSON.stringify(mcp),
    "--tools", mode === "stop" ? "Bash,Read" : "Read",
    "--allowedTools", [...names.map((n) => `mcp__board__${n}`), "Read", "Bash(sleep:*)"].join(","),
    "--append-system-prompt", mode === "tools" ? TOOL_STYLE : STYLE,
  ],
  { cwd: here, stdio: ["pipe", "pipe", "inherit"] },
);

const send = (content) =>
  child.stdin.write(`${JSON.stringify({ type: "user", message: { role: "user", content } })}\n`);
const rows = [];
let turn = -1;
let sentAt = 0;
let seen = {};
let spoken = "";
let stopAt = 0;
let armed = false;

const ask = () => {
  turn += 1;
  if (turn >= LINES.length) return child.stdin.end();
  seen = {};
  spoken = "";
  sentAt = Date.now();
  send(LINES[turn]);
};

const onEvent = (event) => {
  const now = Date.now();
  if (mode === "stop") return onStop(event, now);
  if (event.type === "stream_event") {
    const delta = event.event.delta;
    if (delta?.type === "text_delta") {
      seen.word ??= now - sentAt;
      spoken += delta.text;
      if (seen.sentence === undefined && /[.!?](\s|$)/.test(spoken)) seen.sentence = now - sentAt;
    }
    if (delta?.type === "thinking_delta") seen.thought = true;
  }
  if (event.type === "result") {
    if (mode === "stream") {
      rows.push({ line: LINES[turn], ...seen, total: now - sentAt, spoken: spoken.slice(0, 140) });
      setTimeout(ask, 800);
    } else {
      child.stdin.end();
    }
  }
};

// Stop test: ask for slow work, interrupt it, then say something new.
const onStop = (event, now) => {
  if (event.type === "assistant" && event.message.content.some((c) => c.type === "tool_use") && !armed) {
    armed = true;
    setTimeout(() => {
      stopAt = Date.now();
      child.stdin.write(`${JSON.stringify({ type: "control_request", request_id: "stop", request: { subtype: "interrupt" } })}\n`);
    }, 1500);
  }
  if (event.type === "control_response") rows.push({ what: "interrupt acknowledged", ms: now - stopAt });
  if (event.type === "result" && stopAt) {
    if (!sentAt) {
      rows.push({ what: "work ended", ms: now - stopAt });
      sentAt = Date.now();
      send("Stop, not that. What were you doing just now?");
    } else {
      rows.push({ what: "said", spoken });
      child.stdin.end();
    }
  }
  if (sentAt && event.type === "stream_event" && event.event.delta?.type === "text_delta") {
    if (!spoken) rows.push({ what: "first word after stop", ms: now - stopAt });
    spoken += event.event.delta.text;
  }
};

let rest = "";
child.stdout.on("data", (chunk) => {
  rest += chunk;
  const parts = rest.split("\n");
  rest = parts.pop();
  for (const part of parts) if (part) onEvent(JSON.parse(part));
});

const guard = setTimeout(() => child.kill(), 170_000);
child.on("close", () => {
  clearTimeout(guard);
  if (mode === "tools") {
    let heard;
    for (const row of readFileSync(log, "utf8").trim().split("\n").map((l) => JSON.parse(l))) {
      if (row.event === "heard") heard = row;
      if (row.event === "say" && heard?.line) {
        rows.push({ line: heard.line, sentence: row.t - heard.t, spoken: row.args.text.slice(0, 140) });
        heard = undefined;
      }
    }
  }
  const times = rows.map((r) => r.sentence).filter(Boolean).sort((a, b) => a - b);
  console.log(`== ${mode} ${model} ${effort}: median sentence ${times[Math.floor(times.length / 2)]} ms, worst ${times.at(-1)} ms`);
  for (const row of rows) console.log(JSON.stringify(row));
  writeFileSync(join(here, `result-${mode}-${model}-${effort}.json`), JSON.stringify(rows, null, 1));
});

if (mode === "tools") send("The call has just connected. Begin.");
else if (mode === "stop") send("Run the shell command `sleep 60`, then tell me it finished.");
else ask();
