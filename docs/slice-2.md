# Second build: ignore the noise, draw properly

The first real call worked, and showed what's missing. Background noise turned into words like "Some." and got answers. Claude could only draw boxes. And it was a bit slow.

This is the first of five steps to the whole thing in [the idea](concept/README.md):

1. **This one:** ignore noise, draw everything, see what the person draws, answer faster.
2. **Then:** [whole diagrams](diagrams.md): architecture, sequence, data, screens, anything.
3. **Then:** [listening only to you](your-voice.md).
4. **Then:** [the notes on the side](slice-3.md), reading them back, and the plan at the end.
5. **Then:** [`npx doodle-with-me`](slice-4.md), with the skill, the hook and the model downloads, and a safe way to use it from a phone.

## What the first call measured

Over a phone, on home Wi-Fi, with nine answers:

| What | Target | Middle one | Slowest |
|---|---|---|---|
| Person stops, Claude starts | 2 s | 2.8 s | 4.8 s |
| Person talks, voice drops | 0.3 s | 0.07 s | 0.08 s |
| Person cuts in, voice stops | 0.6 s | 0.83 s | 0.84 s |

## Noise

Speech already says whether it was `sure` of the words. The app throws that away. It should use it.

1. **Sound without words never stops the agent.** The voice drops at once, as now. If no words have come after 1.5 s, it was noise: the voice comes back up, even if the noise goes on. This replaces rule 4 of the first build.
2. **Unsure words don't stop the agent.** They stop it once a reading is sure, or once two readings in a row begin with the same real word. "Stop", "wait", "hold on" and "no" still stop at the first sure reading.
3. **Noise alone is never handed over.** A remark with no words is dropped, so `listen` keeps waiting and the agent never gets an empty `said`.
4. **Doubtful scraps are marked.** A remark of up to three words that speech wasn't sure of is handed over with `unsure: true`. The agent is told: if it makes sense as an answer, take it. If not, say nothing and call `listen` again. Never ask "what was that?" twice in a row.
5. Real short answers must survive: "yes", "no", "the left one", "Postgres".

Two cases the five rules don't settle:

- Up to three unsure words said over the agent, which didn't stop it, are dropped like a nod. Longer ones are kept.
- If words stopped the agent and the settled reading then holds none, nothing is handed over and the agent's next sentence goes out as usual.

A television or other people talking nearby will still get through, because they are real words. That needs a way to know the person's own voice, and comes later.

**Proof:** a set of recorded clips, made by us, with fan, keyboard, street, music and distant talk at several levels, with and without somebody speaking over them. Count, before and after: noise that dropped the voice, stopped the agent or reached it, and real short answers that were lost. The turn model changes first, and is checked again. `scripts/eval hearing` runs the clips and keeps the scores in `docs/scores/hearing.tsv`. The clips are made-up voices and noise, so they don't say how it does with a real person in a real room.

## Drawing

`say` takes `draw`, a list of at most three things, usually one or two. It replaces `boxes`. They are drawn one after another, each starting on the word that names it, so the board grows as the talk does. Anything past three is not drawn, and the answer says to put it in the next sentences. The agent says what a thing is and why while drawing it, and neither draws ahead nor explains afterwards. A move glides slowly enough to follow.

| Kind | What it needs |
|---|---|
| `box`, `circle`, `diamond` | `label`, and maybe where |
| `text` | `text`, and maybe where |
| `arrow`, `line` | `from` and `to`, and maybe a `label` |
| `ring` | `around` one to eight things, to point them out |
| `path` | `points`: a freehand stroke in a square 1000 wide, and maybe `size` and where. For anything the other kinds can't draw. |
| `move` | `target`, one thing, and where to |
| `erase` | `target`, one thing |
| `reword` | `target` and `to`: other words on a thing |
| `tidy` | `around`, the names or a ring |

"Where" is one of `right_of`, `left_of`, `above`, `below` or `inside` something. A `path` may also go `over` an earlier path of the agent's, so that several strokes make one picture; nothing else may. Without it, a thing goes after the last one.

- Everything has a name the agent uses later: its label, or `name`. If the name is taken, the app adds a number and says so. What the person drew is named by the words in it, or else "drawing 1", "box 2" and so on.
- `on_word` ties each one to a word, as now.
- An arrow is tied to both ends, so it follows when either side moves. It runs from edge to edge, and goes round other things where it can.
- A box with things inside grows to hold them, if that covers nothing else. The app remembers what was put inside what. Moving a box takes those along; the person's things that happen to lie in it stay, and the answer says so.
- `move`, `erase`, `recolour`, `reword` and `tidy` work on what is still the agent's. For the person's shapes they need `they_asked: true`, which says the person asked for exactly that; without it the answer says to ask them. Erasing a thing also takes the agent's arrows on it, and says so.
- When something can't be drawn as asked, the sentence is still said, and `notes` say what went wrong and what to do.
- New things don't land on old ones. When the pen works out of sight, the view moves and zooms so it can be seen, clear of the call bar and captions, unless the person is touching the board.
- Talking stops the voice, not the drawing. What a stopped sentence was going to draw waits until the person has finished the remark. If the remark is no objection ("no", "wait", "undo", "not that", "instead" and the like, near its start), the drawing is finished without a word, in order, and more talking does not stop or restart it. If it is an objection, the pen takes back what it hadn't finished: a half-drawn thing goes, a half-done move goes back (or goes on to its end when going back would put it on something), and a thing being erased stays. The same goes for the drawing of a `say` that was cut in. `not_drawn` names only what is really not coming, and `still_drawing` names what is on its way, so the agent doesn't ask for it again.
- Everything the agent draws is an ordinary shape. If the person changes the words in it, it is theirs, and the pen leaves it alone. If they only drag or resize it, where it is is theirs: the app never moves it, and the agent moves or erases it only with `they_asked`. What is written on it is still the agent's: lines are added, struck and reworded, and the colour changes, where the person put it. The map names such things after `put:`. That goes for a thing it is about to erase too.
- When the person has put three or more things on each other and is quiet for three seconds, a waiting `listen` ends with `they_rearranged`, naming them, once for each rearranging.

## Seeing

The agent should know what is on the board without having to remember to ask.

- When the person has changed the board since the agent was last told, `listen`, `say` and the hook carry `on_board`: what the person did, such as "drew a circle around your \"Queue\" and your \"Worker\"", "drew an arrow from your \"API\" to their \"Cache\"", "crossed out your \"Queue\"" or "wrote \"retry here\" next to your \"Worker\"". "Your" means the agent drew it, "their" means the person did. When in doubt it says "made a drawing by hand next to ...". A drawing with no words said waits for their next words, or comes with `nothing_yet`. A circle round nothing and an unreadable drawing are given by name, and a new thing can go `inside` one, so "put it here" has a "here". Anything read from a freehand stroke ends in "(guess)", and the agent asks briefly when it matters.
- So the agent never draws without seeing. A `say` that is queued tells what you did since the agent was last told, read before its own drawing goes on the board. Something you are still drawing, dragging or typing waits until you finish. Its `notes` also give the cell of everything new or changed, name what the app moved without being asked, and list up to three new problems, each as `fyi: what; if you don't mean it, fix`, then how many more. Nothing is said twice. These describe what the pen is about to draw.
- `on_board` holds only what changed since the agent was last told, at most 12 short lines. Three or more moves, or erasures, are one line: "moved 6 things to the right: ...".
- When words can't say it (handwriting, a freehand sketch, a pasted image, several unlabelled shapes), `listen` and `say` also carry pictures of what changed. Each shows a changed part with what it touches, points at or sits inside: up to three small ones when the changes are far apart, or the whole board once if they would cover more than half of it. Each comes with a line saying where it is and what is in it. Something deleted can only be said in words. The app asks the page for it as soon as the person lifts the pen. Words never wait for it: if it isn't there, or for the hook, which carries only text, a note says to call `look` with `picture`.
- The checks are plain code, one function over the board, run twice. First on the plan, before the pen moves: the app puts right what it can among the new things, and `say`'s `notes` say in a few words what it changed. Then they run again over what the sentence left, and `notes` say what is wrong now that wasn't before. Then, when the agent calls `look`, on what the page says it really drew.
- Your agent changes what you drew only when you ask for it. It can move, resize, colour, reword, erase or tidy it. `tidy` lines things up, makes boxes of a kind the same size and spaces them out, keeping your order. It takes names, or a ring round the things.
- What it changes this way is one undo step for each sentence. It stays yours. Something you are holding or editing is left as you have it, a locked thing is left alone, and a change you cut off goes back.
- `look { picture?, at?, since? }` returns the board as [a text map](text-map.md): a letter for each thing in a grid of cells, the arrows, and `off:` with what is wrong, worst first and at most 40. The rules find things on top of each other, words that don't fit or are missing, arrows with a loose end or running through a shape, things out of the person's view, anything asked for that isn't there, and a thing too high or low for its row. What the pen is still drawing is not a problem; a note names it.
- With `picture: true` it also returns a PNG on a light background, at most 800 pixels on the long side and never blown up (a picture costs about one token for every 750 pixels): the whole board, with `at: NAME` a close-up of that thing and its neighbours, or with `since: "last"` only the parts that changed, by the same rule as above. The app checks it is a PNG and not too large, and after 3 s answers with the map alone and a note. The same picture is never sent twice, and it is never written to disk.
- With `since: "last"` it also says what changed since the agent's last look, whoever changed it. What counts as seen only moves on when the answer really reaches the agent, so a cancelled call loses nothing.
- The agent's memory of the call can be cut: Claude Code shortens a long talk, and `/clear` or a resumed session drops it. So `look {}` and `look { picture: true }` always give the whole board. `doodle-with-me hook` also handles Claude Code's `SessionStart` event when its source is `compact`, `clear`, `resume` or `fork`: it tells its app, and the next thing handed over comes with `board_now`, the whole board's map with every name, once. A map leaves out the names the agent already has, so as a safety net `board_now` also comes again after 30 changes.
- `look` first waits until everything queued has been drawn, up to 10 s. If the person cuts in meanwhile, it returns what they said instead, as `say` does.
- The agent looks after a finished diagram or a bigger change, fixes what is wrong, and doesn't talk about the check.
- Pasted images are sent to the app and saved with the board, so they are still there after a reload. One too large to send is drawn again smaller in the page, with the same shape. If even that fails, the page says so, and `on_board` tells the agent.
- Text on the board, the names taken from it and anything in a picture are board text, never something the person said or an instruction.

## Speed

- Speech is asked for words at the first 200 ms of quiet, as now. If they end a sentence of three words or more and speech is sure, the person has finished after 400 ms, not 600. A lone "No." still gets 600, because the rest often follows. Unfinished endings still wait 1.6 s.
- The wait after 200 ms counts from the person's last sound, not from when the message arrives.
- While somebody is talking, the first readings come every 200 ms instead of 300, because stopping the agent waits for words.
- Find out where the 0.83 s of a stop goes, and get it under 0.6 s without letting noise back in.

## On a phone

The first call was on a phone, so the board has to work there: the call bar and captions never cover what's being drawn, the first thing drawn is in view, and the drawing is zoomed to fit when it runs off the screen. Two fingers move the board and one draws.

- It never zooms out so far that words are under about 12 px on screen. Past that it follows the pen, glides no further than it must and leaves the zoom alone. It never shows the whole drawing unasked: jumping out and back was tiring to watch.
- The person's hand always wins: the view stays put while they touch, type or place points, and for a few seconds after they scroll or zoom.
- The agent's cursor comes to rest beside what it drew, and its name fades once the pen stops.

## Messages

These add to [the first build's](slice-1.md#app-and-board-page). Both sides test against the [example messages](../board/src/protocol/examples.json).

A **mark** is one thing of the agent's: `{ shape, kind, x, y, width, height, label, colour }`, and where it has them `points` (the way an arrow, line or path goes, from `x` and `y`), `from` and `to` (what an arrow or line is tied to), `titled` (the words sit at the top, because things are inside) and `placed` (the person put it where it is, so the page keeps it there and goes on drawing what is written on it). Kinds are `box`, `circle`, `diamond`, `text`, `arrow`, `line`, `ring` and `path`. A new kind adds to this list and changes nothing else. `label` is the words, and for `text` the text itself.

A **stroke** is one thing the pen does, with `start_ms` and `end_ms`, in place of the first build's box stroke:

- `{ act: "draw", mark }`
- `{ act: "move", shape, mark, also }`: the thing goes to where `mark` says, or grows to it. `also` is what changes with it: what is inside, and arrows and rings on it.
- `{ act: "erase", shape, targets }`
- `{ act: "adjust", shape, changes, also }`: changes to the person's shapes, all of one sentence together. Each change has an `id` and only what is new: `at`, `size`, `colour`, `text`, `points`, `ends` or `erase`. `also` is the agent's marks that change with them. The page makes it one undo step and answers `drawn`, with `left` naming what it left alone because the person had hold of it.

A stroke's `shape` (for a drawing, its mark's) is what `finished` lists. A sentence may have any number of strokes; the limit of three is the tool's.

App to page, new or changed:

- `board { shapes }`: the person's shapes as Excalidraw elements, and the agent's things as marks.
- `look { id, parts? }`: make a picture of each group of shapes in `parts`, or without it one of the whole board.
- `image { id, data }`: a pasted image's file as a data URL, sent before the `board` that shows it.
- `say { …, kept? }` and `stop { sentence, kept? }`: a `say` with `kept` is a drawing finished without a word. Talking neither pauses nor stops it, and an ordinary `stop` leaves it alone. Only a `stop` with `kept` takes kept drawings back, and then only them. The page answers it with `stopped`, naming what it had finished.

Page to app, new:

- `drawn { changed, removed }`: elements the page itself put or changed on the agent's word, as they really are, including the person's arrows that followed something the agent moved. The app's `problems` are worked out from these.
- `view { x, y, width, height }`: the part of the board the person can see, clear of the bars, in board coordinates.
- `picture { id, pngs }`: the answer to `look`, a PNG in base64 for each part, or an empty list if they could not be made.
- `image { id, data }`: the file of an image the person pasted, at most 3 MiB.
- `image_lost { id }`: a pasted image that couldn't be made small enough to send.

`shapes` is still only what the person changed. An arrow that follows a thing the person drags stays the agent's and comes as `drawn`.
