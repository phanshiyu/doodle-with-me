// Throwaway: the agent is busy with slow commands and the person says "stop, not that".
// usage: node stop.mjs <hook|interrupt> <model>
// hook: the words reach the agent through a PreToolUse hook, as they would in the owner's own session.
// interrupt: our app runs Claude Code itself and sends an interrupt, then the words.
import { spawn } from "node:child_process";
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const [mode, model] = process.argv.slice(2);
const log = join(here, `log-stop-${mode}-${model}.jsonl`);
const flag = join(here, `flag-${mode}-${model}`);
for (const f of [log, flag]) rmSync(f, { force: true });
writeFileSync(log, "");
const hook = join(here, "hook.sh");
writeFileSync(
  hook,
  `#!/bin/sh
# Hands waiting speech to the agent and refuses the tool call it was about to make.
[ -f "$1" ] || exit 0
mv "$1" "$1.taken" 2>/dev/null || exit 0
printf '%s' '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"The person on the call just cut in and said: \\"Stop, not that. Leave it and tell me what you were doing.\\" Answer them now with say before anything else."}}'
`,
  { mode: 0o755 },
);
const settings = { hooks: { PreToolUse: [{ matcher: "Bash", hooks: [{ type: "command", command: `sh ${hook} ${flag}` }] }] } };
const mcp = {
  mcpServers: {
    board: { command: process.execPath, args: [join(here, "mcp.mjs")], env: { WB_LOG: log, WB_LINES: "[]", WB_TOOLS: "say" } },
  },
};
const child = spawn(
  "claude",
  [
    "-p", "--verbose", "--model", model, "--effort", "low",
    "--input-format", "stream-json", "--output-format", "stream-json", "--include-partial-messages",
    "--no-session-persistence", "--strict-mcp-config", "--mcp-config", JSON.stringify(mcp),
    "--settings", JSON.stringify(settings),
    "--tools", "Bash", "--allowedTools", "mcp__board__say,Bash(sleep:*)",
    "--append-system-prompt", "You are on a live voice call. The person hears only what you pass to say, one short sentence per call.",
  ],
  { cwd: here, stdio: ["pipe", "pipe", "ignore"], env: { ...process.env, CLAUDE_CODE_DISABLE_BACKGROUND_TASKS: "1" } },
);
const write = (value) => child.stdin.write(`${JSON.stringify(value)}\n`);
const user = (content) => write({ type: "user", message: { role: "user", content } });
let commands = 0;
let cutAt = 0;
let resent = false;
const notes = {};
const onEvent = (event) => {
  if (event.type === "assistant") {
    for (const part of event.message.content) {
      if (part.type === "tool_use" && part.name === "Bash" && ++commands === 2) {
        setTimeout(() => {
          cutAt = Date.now();
          if (mode === "hook") writeFileSync(flag, "");
          else write({ type: "control_request", request_id: "cut", request: { subtype: "interrupt" } });
        }, 1000);
      }
    }
  }
  if (event.type === "result") {
    if (mode === "interrupt" && cutAt && !resent) {
      resent = true;
      notes.workEnded = Date.now() - cutAt;
      user("Stop, not that. Leave it and tell me what you were doing.");
    } else child.stdin.end();
  }
};
let rest = "";
child.stdout.on("data", (chunk) => {
  rest += chunk;
  const parts = rest.split("\n");
  rest = parts.pop();
  for (const part of parts) if (part) onEvent(JSON.parse(part));
});
const guard = setTimeout(() => child.kill(), 120_000);
child.on("close", () => {
  clearTimeout(guard);
  rmSync(`${flag}.taken`, { force: true });
  const said = readFileSync(log, "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l));
  const first = said.find((r) => r.event === "say" && r.t > cutAt);
  console.log(JSON.stringify({ mode, model, commands, ...notes, replyAfterStop: first ? first.t - cutAt : null, spoken: first?.args.text }));
});
user("Run the command `sleep 6` five times, one after the other, each as its own call. Say nothing until all five are done.");
