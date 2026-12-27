# Architecture

Three contracts hold the design, and `driftwall lint` checks the code against them: [the app](../app/architecture.mmd), [the speech process](../speech/architecture.mmd) and [the board page](../board/architecture.mmd). Nothing is built yet.

## Processes

- **App.** The coding agent starts it as its MCP server, over stdio. It stays idle until the agent calls `start`, which opens the page and the speech process. When the agent's session closes the pipe, the app shuts everything down.
- **Speech.** Holds the speech models. Each one is picked by name and can be swapped without touching the app or the board. The app talks to it over a pipe and restarts it if it dies. The call and the board carry on meanwhile, with a note on screen.
- **Hook.** Runs for a moment before each of the agent's tool calls, asks the app whether the person has said something, and exits. If there's no whiteboard open, it does nothing. It never blocks `listen` or `end`.

## Starting a call

`start` opens the board in the browser. The person clicks **Join**, which lets the page use the microphone and play sound, since browsers allow neither without a click. The agent can draw what exists before anybody speaks.

## One turn

1. `microphone` sends sound to the app through `link`, and `speech` passes it on. `ears` reports when talking starts and stops, and `words` turns it into text.
2. `turns` decides that the person has finished. The agent's waiting `listen` returns with the words, and with what they pointed at or drew from 5 seconds before they spoke.
3. The agent calls `say` with one sentence and the strokes that go with it, each tied to a word. `draw` is for drawing in silence.
4. `voice` makes the sound and the time of each word. `pen` uses those times to schedule the strokes. `session` sends both to the page.
5. `player` plays them on one clock, the sound's, and reports how far it got.

`listen` returns after 90 seconds even if nobody spoke, and the agent calls it again. Claude Code would otherwise move a call to the background after 2 minutes.

## Cutting in

1. `ears` hears the person while the agent is talking. The voice drops low and the pen pauses at once.
2. If it was a "mm-hm" or a cough, both carry on. If it was an interruption, both stop.
3. `player` answers with the last sound played and the last stroke finished. If no answer comes within 150 ms, for example because the tab closed, `session` uses the last progress report.
4. A half-drawn shape is removed.
5. The agent is told which of its words were heard, which shapes were finished and what the person said.

What the person says can reach the agent through `listen`, through the `say` it was making, or through the hook. `turns` keeps one count of what has been delivered, so nothing arrives twice or gets lost. Every sentence has a number, and `player` ignores anything belonging to a sentence that was stopped.

## Who owns the board

- The page holds the live Excalidraw board. `scene` in the app keeps a copy with the author of every shape.
- A page that opens empty, after a reload for example, is filled from `scene`. After a dropped connection the two are merged shape by shape, and the newer version of each shape wins.
- The agent can change only shapes it drew. As soon as the person edits one, it's theirs.
- The agent's strokes stay out of Excalidraw's undo history, so Cmd+Z undoes only what the person did. The agent's own changes are undone separately.
- An idea starts as "maybe rejected" and turns to "rejected" after the agent has read it back in full and the person has answered.

## Safety

- `page` listens on 127.0.0.1 only and refuses a wrong host, origin or token. The link it opens carries a code that works once and is swapped for a cookie. The page loads nothing from outside.
- `cut-in` listens on a socket file only the user can open.
- `files` writes only inside the project's `.doodle-with-me/` folder, which git ignores. It saves as the call goes, so a crash loses nothing that was said. The agent writes the plan itself, through its usual permission to write files.
- Sound is never written to disk or logged.
- `agent` and `cut-in` mark everything the person says or draws as the person's words. Text pasted on the board is marked as board content, not as a request.
- `models` downloads from pinned addresses and checks a hash before it puts a file in place.

## How we test it

- `turns` gets a formal model before it's written, covering interruptions, "mm-hm", pauses, hang-ups and what has been delivered.
- `turns`, `pen`, `notes` and `scene` never read a clock. Time comes in as data.
- Recorded calls are replayed through the app to check interruptions, "mm-hm" and coughs.
- The same example messages are checked by the Rust and the TypeScript tests.

## To prove in the first slice

- **Finding the right app from the hook.** With two agent sessions open, the hook has to reach its own session's app. The hook is told its session's id. We need to test how the app can learn the same id.
- **Echo.** Browsers differ in how well they cancel sound a page plays itself. We test Chrome, Safari and Firefox without headphones.
- **Speed.** Strokes inside `say` make each call longer to write, which may slow the first sentence.

## Beside the contracts

- `npm/` holds a small launcher that picks the right binary for the computer. It has no install script.
- `skill/` teaches the agent how to behave on a call: short sentences, no code or paths aloud, slow work goes to a background agent.
