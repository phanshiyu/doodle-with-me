// Throwaway MCP server for design A. The agent joins the "call" through tools.
// listen() returns the next scripted line; say() and draw() log when they arrive.
import { appendFileSync } from "node:fs";
import { createInterface } from "node:readline";

const log = process.env.WB_LOG;
const lines = JSON.parse(process.env.WB_LINES);
let next = 0;
const mark = (event, extra = {}) =>
  appendFileSync(log, `${JSON.stringify({ t: Date.now(), event, ...extra })}\n`);
const reply = (id, result) =>
  process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", id, result })}\n`);
const text = (value) => ({ content: [{ type: "text", text: value }] });

const tools = [
  {
    name: "listen",
    description: "Wait for the person to speak. Returns their words.",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "say",
    description: "Say one short sentence aloud to the person.",
    inputSchema: { type: "object", properties: { text: { type: "string" } }, required: ["text"] },
  },
  {
    name: "draw",
    description: "Draw one labelled box on the shared whiteboard, optionally with an arrow from an existing box.",
    inputSchema: {
      type: "object",
      properties: { label: { type: "string" }, right_of: { type: "string" }, arrow_from: { type: "string" } },
      required: ["label"],
    },
  },
];

createInterface({ input: process.stdin }).on("line", (raw) => {
  const message = JSON.parse(raw);
  if (message.id === undefined) return;
  if (message.method === "initialize") {
    reply(message.id, {
      protocolVersion: message.params.protocolVersion,
      capabilities: { tools: {} },
      serverInfo: { name: "board", version: "0.0.0" },
    });
  } else if (message.method === "tools/list") {
    reply(message.id, { tools: tools.filter((t) => process.env.WB_TOOLS.split(",").includes(t.name)) });
  } else if (message.method === "tools/call") {
    const { name, arguments: args } = message.params;
    if (name === "listen") {
      mark("listen");
      // A person needs a moment to speak; this also keeps turns apart in the log.
      setTimeout(() => {
        const line = lines[next++];
        mark("heard", { line: line ?? null });
        reply(message.id, text(line ?? "(The person has hung up. Stop now, call no more tools.)"));
      }, 1500);
    } else {
      mark(name, { args });
      reply(message.id, text("ok"));
    }
  } else {
    reply(message.id, {});
  }
});
