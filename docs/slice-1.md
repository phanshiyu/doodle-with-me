# First build: talk, one box, cut in

You talk, Claude answers out loud and draws one box, and you can interrupt it. We're done when somebody has done that with a real microphone and we've timed it.

We're leaving out notes, the plan, arrows, moving things, pointing, the installer, downloading models and Linux.

## What we'll time

| What | Target |
|---|---|
| From the person's last sound to Claude's first sound | 2 s or less, usually |
| From the person's first sound over Claude to the voice dropping | 0.3 s |
| From the person's first sound over Claude to voice and pen stopping, when it's an interruption | 0.6 s |

The app logs when each step happens, never what was said.

## App and speech process

The app listens on a Unix socket in a new folder only the user can open, starts `doodle-speech <socket path> --models <folder>`, and the child connects. Speech also looks in a `<folder>-extra` beside it, if there is one, so models fetched by hand need not go into a folder somebody else owns. Messages never go over stdout, because the speech libraries like to print there.

Each frame is `kind: u8`, `length: u32` little endian, then the payload. A payload over 1 MiB ends the connection.

| Kind | Direction | Payload |
|---|---|---|
| 0 | both | one JSON message, tagged by `type` in snake_case |
| 1 | app to speech | microphone sound: 16-bit little endian mono at 16 kHz |
| 2 | speech to app | voice: `sentence: u64` little endian, then 16-bit little endian mono at the rate its `voice` message gave |

`at_ms` counts how much microphone sound has arrived since the connection opened. That way nobody has to compare clocks.

App to speech:

- `speak { sentence, text }`: make this sentence. Sentences are made in order.
- `cancel { sentence }`: drop this sentence and every one before it. No sound for them is sent after `cancelled`.
- `taken { until_ms }`: the app has used the words up to here. Forget that sound. It sends this when a remark is finished, or at once for talking it drops while it holds no words.

Speech to app:

- `ready { ears, words, voice }`: models are loaded, with the name of each.
- `talking { at_ms }`: somebody started to talk. Sent within 150 ms of their first sound.
- `quiet { at_ms }`: 200 ms without speech. `at_ms` is where the speech ended.
- `heard { from_ms, until_ms, text, sure, settled }`: the words from `from_ms` to `until_ms`. After each `quiet` one comes with `settled: true`, and it covers everything since the last `taken`, so the model hears whole sentences and a later reading replaces an earlier one with the same `from_ms`. While somebody keeps talking, one with `settled: false` comes about every 200 ms for the first 800 ms and then every 300 ms, and covers only what was said since the last pause, so it stays quick. One of those can still arrive just after a `quiet`; the settled one always follows. `sure` is true or false.
- `unclear { until_ms }`: there was real speech up to here and no model could make out a word of it. It follows the empty `heard`.
- `voice { sentence, rate, words: [{ text, start_ms, end_ms }], length_ms }`: comes before the first sound of the sentence. `rate` is samples per second and depends on the voice model. The times and `length_ms` may be estimates.
- `retimed { sentence, words, length_ms }`: better times for a sentence already announced, from a voice that had to guess them at first.
- `voice_done { sentence }`, `cancelled { sentence }`
- `failed { what, sentence? }`: `what` is a fixed code, never text from the call: `models`, `recognition`, `synthesis`, `phonemes`, `too_long` or `bad_message`.

Speech keeps the sound until it is `taken`, at most 30 seconds. Past 20 seconds, the next readings start at the last pause, and the app keeps what was read before it. So a long story loses nothing.

A `taken` can arrive after speech has already read a later pause with the old words in it. The app ignores that reading, and speech reads the pause again without them.

If the speech process dies, the app starts it again and says the unfinished sentences are stopped. After three deaths in a minute it gives up, and the agent's tools say why.

## Swapping models

There are three jobs: hearing you start and stop (`ears`), speech to text (`words`) and text to speech (`voice`). You pick a model for each. Every model gets one file of code, its adapter, and that's the only place that knows how the model works.

- `speech/models.json` lists the models: name, job, adapter, files with their SHA-256, licence, and settings such as the voice's name. A second voice for the same adapter is a new entry and needs no code.
- `--models` can be given more than once. Each file is taken from the first folder that has it.
- `doodle-speech --ears NAME --words NAME --voice NAME` picks them. The defaults are in `models.json`.
- An adapter may run the model itself or talk to another program that does.
- Every adapter for the same job passes the same tests: it cancels in time, says what it can't do, and sends no sound after a cancel.
- An unknown name, a missing file or a wrong hash stops the start with a message that names the model. It never quietly picks another one.

The thinking is done by whatever model your agent uses.

## App and board page

Both sides test against the same [example messages](../board/src/protocol/examples.json). Sentence numbers only go up for as long as the app runs, also when the page reconnects.

One WebSocket at `/call`. Text frames are JSON tagged by `type`. Binary frames start with one byte, `1` for microphone sound (as above) and `2` for voice (as above, with the sentence number).

App to page:

- `board { shapes }`: what is on the board. Sent on connecting. The person's shapes are Excalidraw elements. The agent's boxes are strokes without the times, until the person changes one; from then on it's an element like any other.
- `call { state }`: `waiting`, `open` or `ended`.
- `doing { what }`: `reading`, `searching`, `running` or `thinking`. The page shows it until the next `say`.
- `say { sentence, text, rate, words, length_ms, strokes }`: a sentence is about to play. Its sound follows. The page shows `text` as the caption while it plays; it is empty when only the pen moves.
- `say_done { sentence }`: all its sound has been sent.

  Sentences line up in the page. It never holds back a later message, such as `resume` or `stop`, because one is still playing.
- `duck { sentence }`, `resume { sentence }`: drop the voice to a fifth and pause the pen, or carry on. They apply to everything the page plays from then on, not only to that sentence. The voice goes on quietly while ducked, so a sentence can end, and the pen catches up on `resume`.
- `stop { sentence }`: stop this sentence and drop everything belonging to it or an earlier one, including what arrives later.
- `caption { who, text }`: `who` is `you` or `agent`.

A stroke in this slice is `{ shape, kind: "box", x, y, width, height, label, colour, start_ms, end_ms }`. Times count from the start of the sentence's sound. `shape` is a string the app makes up and never reuses. Colours are `blue`, `green`, `yellow`, `red` and `plain`.

Page to app:

- `join {}`, `mute { on }`, `hang_up {}`
- `progress { sentence, played_ms, finished }`: every 100 ms while a sentence plays. `finished` lists the shapes completed.
- `played { sentence }`: the sentence and its strokes ended. While ducked it can come with a box unfinished. The pen finishes it on `resume`, and a later `stop` removes it.
- `stopped { sentence, played_ms, finished }`: the answer to `stop`, with the same number. Any earlier sentence it cuts off sends a last `progress` first.
- `shapes { changed, removed }`: what the person changed, as Excalidraw elements. Never the agent's own strokes.

## The agent's tools

- `start {}`: opens the board and waits up to 60 s for the person to join. Says whether they did.
- `listen {}`: returns `{ said, heard_of_you }` when the person has finished (with `unsure: true` when `said` is a few words speech wasn't sure of), `{ nothing_yet: true }` after 90 s, or `{ ended: true }`. It returns `{ answer_first }` when the person's last words already went out with a `say`, a `look` or a hook and the agent hasn't said anything since. When `said` joins more than one finished remark, `each` lists them one by one, in order. When it has `said`, it also says `first`: a short fixed hint to start the answer with two to six words, alone.
- `say { text, boxes? }`: one sentence. A box is `{ label, colour?, right_of?, on_word? }`. It returns as soon as the sentence is queued, so the agent can write the next one while the first plays. If the person cut in, it returns `{ cut_in: true, heard_of_you, said? }` and says nothing.
- `end {}`

`heard_of_you` is the part of the agent's last sentences that was really played, in words.

## Starting it, and staying private

- The agent starts `doodle-with-me` as an MCP server over stdin and stdout. Only MCP messages go to stdout; the log goes to stderr. ([Setup](slice-4.md#how-claude-code-reaches-it) now uses a small server unless you ask for `--stdio`.)
- Nothing else starts until the agent calls `start`: no page, no speech process, no files.
- The page is on 127.0.0.1, on a port the computer picks, or the one `--port` names. With `--no-browser` nothing opens, and `start` gives the agent the link straight away. That is how you use the board from another computer, through an SSH tunnel; the page itself never listens on the network. The link has a random code that works once and is swapped for a cookie. Every request needs the cookie, the right `Host`, and for the WebSocket the right `Origin`. A second tab replaces the first: the app closes the old one's WebSocket with code 4001, and that tab stops redialling.
- The page may load nothing from elsewhere (`Content-Security-Policy`).
- `end`, a hang up, or the agent quitting stops the speech process, the page and the microphone. Nothing is left running.
- What was said goes to the agent marked as the person's words. Text that was on the board is marked as board text, never as something they said.

## The hook

`doodle-with-me hook` runs before each of the agent's tool calls, except for our own tools. It finds the app of its own session and asks whether the person said something. If not, or if there's no call, it prints nothing and the tool runs. It usually takes about 10 ms, and gives up after 150, and any fault of its own lets the tool run.

If the person did say something, the tool call is held back and the agent gets the words instead. It can run the tool again if it still wants to.

If there is nothing new, but the agent has their words and hasn't said anything since, they are waiting in silence. The call is held back once, asking the agent to say in a few words what it's going to look up. That happens at most once for their words, not at all if the words came through the hook (that already asked for an answer), and never for a subagent. The next try runs the tool.

While a tool runs and nothing is being said, the page shows a quiet line where the captions are: "Claude is reading files", "searching", "running a command", or "thinking" when nothing has happened for 2 s after the person finished. It comes from the kind of tool only, never a file name or a command, and goes when the voice starts.

Two sessions open at once must never hear each other's words. If the hook can't tell which app is its own, it stays quiet; `listen` hands the words over later.

## What's saved

Each call gets a folder in `.doodle-with-me/` in the project: `board.json` and `words.jsonl`, written as things happen. `.doodle-with-me/.gitignore` holds `*`. We never touch the project's own `.gitignore`, and never save sound. If the folder can't be written, the call goes on and `start` says so.

## The rules for turns

[A formal model](../models/turns/Turns.tla) checks these.

1. A remark is all the talking until the person has finished. They have finished after 600 ms of quiet. It's 400 ms after a finished sentence of three words or more that speech is sure of, and 1.6 s if the words end in a way that nobody ends a sentence ("and", "but", "the").
2. While the agent is talking, `talking` ducks at once.
3. Words stop the agent when speech is sure of them, or when two readings in a row begin with the same real word. Listening noises ("mm-hm", "yeah", "right", "okay", "I see") never do. If nothing stopped it by the time of the quiet, it carries on, and a nod or up to three unsure words are dropped. If its last sentence had ended before that quiet, they're an answer and are kept. So is a yes ("yes", "yeah", "yep", "okay", "ok", "right") while the last queued sentence is being said, if it ends with a question mark. The sentence goes on, and the agent is told once it has ended. A remark of a few unsure words that don't object, left waiting, doesn't refuse the agent's next sentence: it is queued as usual, and the words come with the next `listen`. Sure words, words that object and somebody talking right now still do.
4. Sound with no words never stops the agent. After 1.5 s of it the voice comes back up, even if the sound goes on, and nobody waits for it to end. Words that show up later still count.
5. A remark with no words is dropped. A stop keeps the sentence it stopped and everything queued behind it until the last words are in, and no `say` or `listen` is answered before then. If there were no words, or only listening noises, the app says those sentences again itself, in order, each from its start, with what the pen hadn't finished. If there were words, they're thrown away, and the next thing the agent is told has `not_said`: the ones that were never heard at all, cut short.
6. What the person said is given to the agent exactly once. A hook is shown the words, prints them, and then acknowledges; until then nothing else hands them over.
7. Nothing from a stopped sentence is ever played or drawn afterwards.
8. A `say` that reaches the app less than 800 ms after words went out with a `say` or a `look` was written before the agent could read them: the fastest real answer took 1.3 s. It is not queued and not spoken. It comes back as a cut-in without the words again, with its drawing held as the first one's, and it answers nothing, so the words stay owed. A `listen` that came with them ends at once with `answer_first`.
9. `listen` never waits while words that went out another way are still unanswered. The agent often sends `say` and `listen` in one go and gets neither answer until both are back, so a `listen` that kept waiting would leave both sides silent. It ends with `answer_first`, once for the same words: an agent that chose to say nothing can listen on.
10. A sentence that returned `queued: true` is played to its end, or cut or thrown away by words and then named to the agent, in `heard_of_you` or `not_said`. Nothing disappears silently.
11. When at least 250 ms of speech gives no words, speech tries once more: the same sound twice in a row, and then a second model (SenseVoice), believed only if it says three words or fewer. If there is still nothing and the agent's last sentence was a question the person heard to the end, `listen` returns `{ unclear: true }` so it can ask what they said. It does that once until there are words again.

## The page

- It is the Excalidraw editor, full screen, working as Excalidraw does, with the call bar at the bottom, the agent's cursor on the board and captions. [The concept film's source](concept/film/film.jsx) shows the look to match.
- Before joining, one panel says who is calling and has a **Join** button. If the microphone is refused, it says so and how to fix it.
- The agent's box is dragged out from its corner, then its label is typed, as in the film.
- A half-drawn box disappears on `stop`.
- The voice goes straight to the speakers (`AudioContext.destination`), never through a `MediaStream`. Chrome stretches and shrinks a stream's sound to keep it in time (`media/base/audio_shifter.h`), and people heard that as a second, deeper voice. Chrome cancels the echo of everything it plays to a speaker, so the way round isn't needed.
- The agent's strokes use `CaptureUpdateAction.NEVER`.
