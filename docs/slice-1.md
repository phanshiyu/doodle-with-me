# Slice 1: the thinnest real session

You talk, Claude answers aloud, draws one box, and you can cut in. It's done when somebody has done that with a real microphone and we have numbers for it.

Out of scope: notes, plan, arrows, moving shapes, pointing, the npm launcher, model downloads, Linux. The parts that stay out keep their dotted arrows in the contracts.

## Numbers to measure

| What | Target |
|---|---|
| From the person's last sound to Claude's first sound | 2 s or less, usually |
| From the person's first sound over Claude to the voice dropping | 0.3 s |
| From the person's first sound over Claude to voice and pen stopping, when it's an interruption | 0.6 s |

The app logs the time of every step of a turn, without the words.

## App and speech process

The app listens on a Unix socket in a new folder only the user can open, starts `doodle-speech <socket path>`, and the child connects. Stdout and stderr of the child are never read as messages, because native libraries write to them.

Each frame is `kind: u8`, `length: u32` little endian, then the payload. A payload over 1 MiB ends the connection.

| Kind | Direction | Payload |
|---|---|---|
| 0 | both | one JSON message, tagged by `type` in snake_case |
| 1 | app to speech | microphone sound: 16-bit little endian mono at 16 kHz |
| 2 | speech to app | voice: `sentence: u64` little endian, then 16-bit little endian mono at the rate its `voice` message gave |

Times called `at_ms` count microphone sound received since the connection opened, so no two clocks have to agree.

App to speech:

- `speak { sentence, text }`: make this sentence. Sentences are made in order.
- `cancel { sentence }`: drop this sentence and every one before it. No sound for them is sent after `cancelled`.
- `taken { until_ms }`: the app has used the words up to here. Forget that sound.

Speech to app:

- `ready { ears, words, voice }`: models are loaded, with the name of each.
- `talking { at_ms }`: somebody started to talk. Sent within 150 ms of their first sound.
- `quiet { at_ms }`: 200 ms without speech. `at_ms` is where the speech ended.
- `heard { from_ms, until_ms, text, sure, settled }`: the words since the last `taken`. After each `quiet` one comes with `settled: true`. While somebody keeps talking, one with `settled: false` comes about every 300 ms.
- `voice { sentence, rate, words: [{ text, start_ms, end_ms }], length_ms }`: comes before the first sound of the sentence. `rate` is samples per second and depends on the voice model. The times may be estimates.
- `voice_done { sentence }`, `cancelled { sentence }`
- `failed { what, sentence? }`: `what` is a fixed code, never text from the call.

## Swapping models

Hearing speech start and stop (`ears`), sound to text (`words`) and text to sound (`voice`) are three slots. Each slot has one small interface, and every model is an adapter behind it, in its own file. Nothing outside the adapter knows the model's sample rate, file names or quirks.

- `speech/models.json` lists the models: name, slot, adapter, files with their SHA-256, licence, and settings such as the voice's name. A second voice for the same adapter is a new entry and needs no code.
- `doodle-speech --ears NAME --words NAME --voice NAME` picks them. The defaults are in `models.json`.
- An adapter may run the model itself or talk to another program that does.
- Every adapter passes the same tests for its slot: it cancels in time, says what it can't do, and never sends sound after a cancel.
- An unknown name, a missing file or a wrong hash stops the start with a message that names the model. It never falls back to another model in silence.

The model that does the thinking is whichever one your agent runs, so there's nothing to swap here.

## App and board page

One WebSocket at `/call`. Text frames are JSON tagged by `type`. Binary frames start with one byte, `1` for microphone sound (as above) and `2` for voice (as above, with the sentence number).

App to page:

- `board { shapes }`: what is on the board. Sent on connecting.
- `call { state }`: `waiting`, `open` or `ended`.
- `say { sentence, rate, words, length_ms, strokes }`: a sentence is about to play. Its sound follows.
- `say_done { sentence }`: all its sound has been sent.

  Sentences line up in the page. It never holds back a later message, such as `resume` or `stop`, because one is still playing.
- `duck { sentence }`, `resume { sentence }`: drop the voice to a fifth and pause the pen, or carry on. They apply to everything the page plays from then on, not only to that sentence. The voice goes on quietly while ducked, so a sentence can end, and the pen catches up on `resume`.
- `stop { sentence }`: stop this sentence and drop everything belonging to it or an earlier one, including what arrives later.
- `caption { who, text }`: `who` is `you` or `agent`.

A stroke in this slice is `{ shape, kind: "box", x, y, width, height, label, colour, start_ms, end_ms }`. Times count from the start of the sentence's sound. Colours are `blue`, `green`, `yellow`, `red` and `plain`.

Page to app:

- `join {}`, `mute { on }`, `hang_up {}`
- `progress { sentence, played_ms, finished }`: every 100 ms while a sentence plays. `finished` lists the shapes completed.
- `played { sentence }`: the sentence and its strokes ended.
- `stopped { sentence, played_ms, finished }`: the answer to `stop`.
- `shapes { changed, removed }`: what the person changed, as Excalidraw elements. Never the agent's own strokes.

## The agent's tools

- `start {}`: opens the board and waits up to 60 s for the person to join. Says whether they did.
- `listen {}`: returns `{ said, heard_of_you }` when the person has finished, `{ nothing_yet: true }` after 90 s, or `{ ended: true }`.
- `say { text, boxes? }`: one sentence. A box is `{ label, colour?, right_of?, on_word? }`. It returns as soon as the sentence is queued, so the agent can write the next one while the first plays. If the person cut in, it returns `{ cut_in: true, heard_of_you, said? }` and says nothing.
- `end {}`

`heard_of_you` is the part of the agent's last sentences that was really played, in words.

## The rules for turns

[A formal model](../models/turns/Turns.tla) checks these.

1. The person has finished after 600 ms of quiet. If the words end in a way that nobody ends a sentence ("and", "but", "the"), it's 1.6 s.
2. While the agent is talking, `talking` ducks at once.
3. A `heard` with only listening noises ("mm-hm", "yeah", "right", "okay", "I see") or no words, followed by quiet, resumes and is dropped. If the agent's last sentence ended before that quiet, a nod is an answer and is kept. Any other words stop. "Stop", "wait", "hold on", "no" and "hello" stop at the first `heard`.
4. After 700 ms of steady speech with no words yet, stop anyway.
5. After a stop, queued sentences are dropped, and `listen` waits for the person to finish.
6. What the person said is given to the agent exactly once. A hook is shown the words, prints them, and then acknowledges; until then nothing else hands them over.
7. Nothing from a stopped sentence is ever played or drawn afterwards.

## The page

- It is the Excalidraw editor, full screen, working as Excalidraw does, with the call bar at the bottom, the agent's cursor on the board and captions. [The concept film's source](concept/film/film.jsx) shows the look to match.
- Before joining, one panel says who is calling and has a **Join** button. If the microphone is refused, it says so and how to fix it.
- The agent's box is dragged out from its corner, then its label is typed, as in the film.
- A half-drawn box disappears on `stop`.
- Voice goes through an `<audio>` element fed by a `MediaStream`, so the browser's echo cancelling sees it.
- The agent's strokes use `CaptureUpdateAction.NEVER`.
