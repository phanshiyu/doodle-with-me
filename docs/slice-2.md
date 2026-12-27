# Second build: ignore the noise, draw properly

The first real call worked, and showed what's missing. Background noise turned into words like "Some." and got answers. Claude could only draw boxes. And it was a bit slow.

This is the first of three steps to the whole thing in [the idea](concept/README.md):

1. **This one:** ignore noise, draw everything, see what the person draws, answer faster.
2. **Then:** the notes on the side, reading them back, and the plan at the end.
3. **Then:** `npx doodle-with-me`, with the skill, the hook and the model downloads, and a safe way to use it from a phone.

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

`say` takes `draw`, a list of up to six things, drawn in order as the sentence is spoken. It replaces `boxes`.

| Kind | What it needs |
|---|---|
| `box`, `circle`, `diamond` | `label`, and where: `right_of`, `left_of`, `above`, `below` or `inside` something |
| `arrow`, `line` | `from` and `to`, and maybe a `label` |
| `text` | `text`, and where |
| `ring` | `around` one or more things, to point them out |
| `move` | one of the agent's own things, and where to |
| `erase` | one of the agent's own things |

- Everything has a name the agent uses later: its label, or `name` when two would be the same. Names also work for what the person drew, by the words in it.
- `on_word` ties each one to a word, as now.
- An arrow is attached to both ends, so it follows when either side moves. It runs from edge to edge, not through other things where that can be avoided.
- `move` and `erase` only work on what is still the agent's. For the person's shapes the answer says to ask them.
- When something can't be drawn as asked, the sentence is still said, and the result says what went wrong and what to do.
- New things never land on top of old ones, and the view follows the pen unless the person is busy drawing.

## Seeing

- `look {}` returns what is on the board: name, kind, who drew it, rough place, and what each arrow connects. Freehand drawing comes as "a drawing", with what it surrounds or touches.
- When the person drew, moved or erased something, or circled it, from 5 seconds before they spoke until they finished, `said` comes with `on_board`: what they did, in the same words as `look`. "Put it here" then has a "here".
- Board text is marked as board text, as before.

## Speed

- Speech is asked for words at the first 200 ms of quiet, as now. If they end a sentence and speech is sure, the person has finished after 400 ms, not 600. Unfinished endings still wait 1.6 s.
- The wait after 200 ms counts from the person's last sound, not from when the message arrives.
- While somebody is talking, the first readings come every 200 ms instead of 300, because stopping the agent waits for words.
- Find out where the 0.83 s of a stop goes, and get it under 0.6 s without letting noise back in.

## On a phone

The first call was on a phone, so the board has to work there: the call bar never covers what's being drawn, the first thing drawn is in view, and the drawing is zoomed to fit when it runs off the screen.
