# How we know it's good

"It seemed fine when I tried it" isn't enough. Everything that can be better or worse gets a score, and a change that makes a score worse doesn't go in. We learned most of this from two open source projects (both MIT): [Hex](https://github.com/anomalyco/hex), which scores its hearing and typing, and [Bloodshot](https://github.com/anomalyco/bloodshot), which scores pictures.

## The rules

1. **Know the right answer first.** Each case comes with what should happen, written down before the run.
2. **Tune on one half, judge on the other.** Settings are chosen on the practice cases. The rest are kept apart and decide whether it got better. Nobody tunes on those.
3. **Include traps.** Cases where the right thing is to do nothing: noise nobody should answer, a drawing with no fault in it.
4. **A missing answer counts as wrong**, never as skipped.
5. **Same input, before and after.** Report both numbers, the worst cases by name, the time and the memory, not only an average.
6. **Run it more than once.** Models and microphones vary. Compare the old version with itself first: a difference smaller than that means nothing.
7. **Say what it doesn't show.** Made-up voices aren't people, and ten cases aren't a thousand.
8. **Private things stay private.** Real calls can help us find problems, on the computer they happened on and with permission. They never go into the repo and never decide a release.

How the agent reads the board, and how that was scored, is in [the text map](text-map.md).

## What gets a score

| Part | Cases | Scores |
|---|---|---|
| Hearing | sentences in several voices, clean and with noise, music and other people | wrong words, words made up from noise, short answers lost |
| Taking turns | nods, coughs, cut-ins, pauses to think | wrongly stopped, wrongly ignored, answered too early, time to each |
| Only listening to you | two people, a television, its own voice | strangers let through, your words lost, by length |
| Drawing | [the six tasks](diagrams.md), and small edits | faults found by code (overlaps, loose arrows, cut-off text), right things joined, how much moved, things per sentence, seconds of silence |
| Seeing | shapes, arrows, circles, handwriting and sketches made by a script, neat and messy | named right, guessed wrong, said "not sure"; tokens and time |
| Checking itself | good drawings and ones with a planted fault | faults found, false alarms, fixed at the first try |
| Notes and plan | written-out calls with known decisions | decisions caught, made up, put in the wrong list |
| Whole calls | scripted calls with a person who mumbles, cuts in, drags and changes their mind | things on each other, loose arrows, arrows through things, words on things, seconds until a thing is drawn, what never came, what a cut-off made worse or put back, what a rearranging left behind, calls refused, refusals in a row, reasons written |
| Speed and size | every run | the middle one and the slowest of ten, memory, tokens |

## Whole calls

Our first scripted test calls passed ten of ten, and the first real call was bad. The scripted person was polite: never cut in, never mumbled, never dragged anything, never changed the plan. So this eval has a person who does all of that, and it scores the board the person would see, over time, not the last picture.

```
scripts/eval calls test      the scores' own tests, on boards made by hand (seconds)
scripts/eval calls check     types and lint of this folder
scripts/eval calls replay    scripted calls against the real app, no model (about 5 minutes three at a time, 11 one by one)
scripts/eval calls live      real Claude Code against a scripted person; prints its cost first
```

Run the last two as `heavy scripts/eval calls replay`. `replay` takes `--binary PATH` (default `target/release/doodle-with-me`), `--only a,b`, `--json FILE`, `--at-once N` (3) and `--repeat N` (1, plays each scenario that many times). `live` takes `--script NAME`, `--half practice|judge`, `--runs N` (3), `--at-once N` (2) and `--dry`, which only prints the estimate.

Scenarios play several at once because the Mac is mostly idle while a replay runs in real time. Each has its own app, its own browser context and its own page, so none sees another. While you work on one thing, replay only that (`--only`), and run the full set twice at the end.

**Replay** starts the real app with a stand-in speech process, and joins it with the real board page in Chromium. A scripted agent makes the tool calls. A scripted person speaks in pieces, mumbles, coughs, drags, resizes, undoes and deletes. What the page really drew is read from what it tells the app, so arrows and words are scored where the person would see them. The voice takes a fixed 1.2 s plus 0.1 s a word to start, so first-sound times show the app's own delay and nothing about Kokoro.

| Scenario | Reproduces | What it does |
|---|---|---|
| polite-baseline | none | waits its turn, asks twice |
| mumble-cancels-drawing | A | agrees to a drawing, then a short word is misheard six times |
| remark-is-no-objection | A | "No problem, that sounds good, go on" over a sentence that draws a cache: it begins like an objection and is none |
| objection-right-after-a-cutoff | A | "No, wait, not a cache" over the same sentence: nothing of the cache is drawn, and the agent is told |
| replan-changes-the-design | B | plans, shows, re-plans with the storage first, then top to bottom |
| cutoff-puts-the-thing-back | C | the person drags a box onto another, asks for it to be moved, and speaks as it moves |
| arrows-join-what-they-should | D | arrows are shown after a re-plan moved their ends |
| boxes-dragged-into-a-heap | E | eight boxes and a list are dragged onto one spot; then the agent edits the list |
| heap-ends-a-waiting-listen | E | four boxes are dragged onto one spot and the person is quiet: the waiting listen ends with `they_rearranged`, once |
| list-dragged-while-spoken | E | a list is dragged while its lines are still being said |
| dropped-things-stay-in-look | F | dropped plans and cut-off drawings, then a look |
| draw-on-the-existing-diagram | G | a cache, a user and a second "viewer" on a diagram that is there; the second person is refused and drawn as an arrow from the first |
| second-diagram-needs-a-reason | G | a diagram is on the board and a second one is planned under a new name: refused, and the first is changed instead |
| crowded-board-replans-twice | B | lists round a small plan, a plan that adds a storage after the agent recoloured parts and was cut off three times, then a plan that changes again |
| crowded-cutoff-puts-the-storage-back | C | the storage lies on the relay, the agent says it will move it, and the person asks what happened before it is drawn |
| crowded-new-arrow-joins-its-ends | D | the new arrow is shown, then drawn again by hand: one arrow between two things, joined at both ends, words on none |
| reason-is-needed | the rule | a plan puts two parts in one cell: refused once, then taken with a written reason |
| reason-is-missing | the rule | the same plan with no reason: refused, nothing of it kept or drawn |
| lines-crowded-line-is-refused-then-mended | the rule | the person pulls an arrow down until it lies about 20 px above where the next one will run: that arrow is refused once, with both named, how close and how long, and one change; the agent makes that change and it is drawn |
| lines-crowded-line-with-a-reason | the rule | the same arrow, refused once, then drawn with a written reason for that pair |
| trap-legal-drawings-are-never-refused | trap | parts in an area, a ring, a label on its own arrow, an arrow between neighbours: none refused |
| says-sent-before-the-words-are-read | live-8 | the agent's `say`, a second `say` and a `listen` arrive one after the other just as the person finishes: the second must come back as a cut-in, the `listen` must end at once with `answer_first` |
| direction-change-lays-out-afresh | live-1 | the same flowchart planned left to right, then top to bottom, with a box the person dragged: the parts end up top to bottom, the dragged box stays, the answer says laid out afresh |
| list-dragged-by-an-arrow-grows | live-2 | the person drags a list to lie just above an arrow, and the agent adds four lines: none refused |
| plan-crossing-is-shown-not-refused | live-9 | a plan whose arrows have to cross, then every part and arrow shown: none refused |
| unsure-scraps-do-not-refuse-the-sentence | live-3 | "Yes, do that." and six unsure scraps a second apart: no sentence comes back as a cut-in for the scraps |
| several-remarks-come-one-by-one | live-4 | four remarks while the agent works: `each` lists them and all four are drawn |
| same-diagram-under-a-new-name-is-refused | live-10 | the grown diagram planned under a new name with a long reason: refused, then planned under the old name |
| trap-cough, trap-nod, trap-tiny-drag, trap-talk-after-a-finished-drawing, trap-noises-between | traps | the right result is that nothing changes |

`live-N` names a fault that live calls with real Claude showed before beta 11. A to G are the faults of the first real call; the report of a run says which of them it reproduced. B, C and D came back in the second real call on a board that was not empty (lists round the plan, parts recoloured, several cut-offs), which the first scenarios for them missed; the `crowded-` ones are those. The agent in a replay is a script, so it cannot do what a model does on its own, such as starting a second diagram or drawing a second user unasked. Those are only reproduced by the live scripts. The replay shows whether the app lets them happen.

A loose arrow end (H) has no replay of its own: the app never draws an arrow between things that aren't there, so a script can't make one. `app/src/app/pen/tests/loose.rs` tries it: refused without a reason that says which end is free, accepted with one, and none left after 300 random moves, re-plans and cut-offs.

**Live** runs `claude -p` (Opus at low effort) against a person who reacts to the board: if a thing they asked for or agreed to isn't there after 8 s of the agent being quiet, they ask where it is. Six scripts, three to practice on and three to judge with, three runs each: polite, mumbler, changer (practice); impatient, heaper, big (judge). The whole set (18 calls) takes about an hour and a half and about $12 of the allowance, so it runs on purpose, before a release.

Beta 11 on 31 December 2026: 5 of 18 calls met every limit. Nothing lay on anything in any of them. The first round, before the fixes it led to, met 4 of 18. We measured the answer from the person's last words to the first sound: the middle one went from 5.2 to 4.4 s, the slowest of ten from 7.4 to 5.5 s. What still misses its limit is a large drawing (the last of eight things comes after about 45 s, since each is explained as it is drawn), the first sound for somebody who goes on mumbling, and twice two arrows that share a line.

**Scores.** Each is worked out by code from the board over time and the tool calls, lower is better, and each names its worst case. The limits are written in each scenario file before it is run, and a score that could not be measured fails.

- seconds that things of the agent's lie on each other or on words, when the person didn't cause it (a shape with a background that hides a smaller one counts)
- arrows closer than 24 px side by side for 40 px or more (pairs, and how many px), arrows along a thing they don't join or the border of an area, arrows through an area that isn't theirs where a way round is at most half as long again, words within 8 px of another line or a thing, words that don't stand on their arrow
- arrows with an end on nothing, arrows meant for two things that don't join them, arrows lying on each other, arrows through things they don't join, arrows' words on things, two arrows between the same two things, words on things
- calls refused for a fault of the agent's own, refusals in a row for one drawing, reasons written, a reason that was needed and not written, a refusal that should have come and didn't, what a refused call was to draw that is on the board anyway
- a move the agent asked for that a cut-off took back to where it lay on another thing
- seconds from the person asking or agreeing until the thing is on the board (middle, slowest)
- things an answer said were not coming (`not_drawn`) that came anyway, though nobody asked for them again
- the share of what the agent asked to draw that never came, and how often it asked again
- sentences that say something is there when it isn't
- things a cut-off made worse than just before it
- after the person rearranges: seconds until the agent mentions or repairs it, lines lost, edits refused, lines the map no longer shows, seconds until the app said they piled things up, and how often it said it again
- a second diagram, a thing twice, bits far from the diagram when the person asked to use it
- times the person had to ask again
- seconds from the person stopping until the first sound (middle, slowest)
- after a marked quiet point, stops, board changes and answers to a sound

`scripts/eval calls test` checks the scores with small boards made by hand, a good one and a bad one for each, and with a score that always passes, which the bad boards must catch.

**What it can't see.** The voice is silence, the person is a script, and the recogniser's mistakes are the ones we wrote. The replay's agent is not a model. Overlaps are found from the boxes' rectangles, so a thin shape drawn through another is missed. Scores of real calls stay on the computer they happened on.

## Room between lines

`scripts/eval diagrams` and the test `eval_diagrams_lines` count crowded lines on every diagram of the set and on a made-up airline diagram of 39 parts, 6 areas and 37 arrows. The limits were written before the first run: no pair of arrows under 24 px, at most one pair in ten arrows under 32 px, nothing along a thing or through an area with a way round, no words near a line, and a diagram may grow by 15% in the middle and 30% at worst.

Beta 11 against beta 12, on 31 December 2026 (release build):

| Diagram | Arrows | Pairs under 24 px (before / after) | Pairs under 32 px | Along a thing | Through an area, way round | Area, thousand px² |
|---|---|---|---|---|---|---|
| Instagram, then 100 times | 26 | 12 / 0 | 12 / 1 | 8 / 0 | 5 / 0 | 4,086 / 4,045 |
| TikTok upload and feed | 25 | 1 / 0 | 3 / 0 | 2 / 0 | 0 / 0 | 3,777 / 3,812 |
| Tables | 7 | 0 / 0 | 1 / 0 | 0 / 0 | 0 / 0 | 461 / 527 |
| Order states | 12 | 2 / 0 | 2 / 0 | 0 / 0 | 0 / 0 | 1,414 / 1,481 |
| Copies and what splits | 10 | 1 / 0 | 3 / 0 | 0 / 0 | 0 / 0 | 2,451 / 2,451 |
| large photos | 9 | 0 / 0 | 0 / 0 | 1 / 0 | 1 / 0 | 1,658 / 1,719 |
| large photos, scaled up | 15 | 1 / 0 | 1 / 0 | 5 / 0 | 0 / 0 | 2,647 / 2,694 |
| large videos | 15 | 0 / 0 | 3 / 0 | 0 / 0 | 0 / 0 | 2,574 / 2,486 |
| large payments | 13 | 5 / 0 | 5 / 0 | 1 / 0 | 0 / 0 | 2,906 / 2,906 |
| airline (made up) | 37 | 10 / 0 | 11 / 0 | 3 / 0 | 0 / 0 | 12,852 / 12,852 |

The other two diagrams of the set (Home screen and like, Town cat and pie) had none before and have none now. 300 random graphs of 4 to 35 parts: 246 had two arrows under 24 px for 40 px or more in beta 11, 1 has now, none have parts on each other, none are refused.

**Crossed arrows.** With ELK setting out what is new, on 1 January 2027: the 12 diagrams together went from 25 crossed pairs to 19, and the 300 random graphs from 2,176 to 386, in the same room. The tests allow 25 and 500. The largest plan takes 0.4 s (0.06 s before).

**What it doesn't show.** The count is of lines in the layout. It doesn't say the picture is good: the airline diagram still has long arrows that cross areas on the way round, and a part with many arrows is now taller. A call that draws lines too close by hand is not refused yet.

## The voice

Chatterbox Turbo on an M1 Mac mini with 8 GB, its worst case, 28 December 2026. Over 70 sentences of a made-up call:

| | 4 words or fewer | Longer |
|---|---|---|
| First sound (middle / slowest in ten) | 1.5 / 1.9 s | 2.1 / 2.1 s |
| Times real time (middle) | 0.70 | 0.66 |
| Longest the sound ran dry, played as it came | none | 0.3 s |

- **Words wrong: 2.3%** (10 of 428), heard by Parakeet Unified. Most are Parakeet writing "rights" for "writes" or "desk" for "disk".
- **Memory:** the speech process peaks at 1.6 GB with Parakeet and SenseVoice loaded (1.35 GB with Kokoro).
- **Pitch** moves more than Kokoro's: a voice with expression does. It still sounds like one person. The numbers are below.
- **The GPU doesn't help.** ONNX Runtime's CoreML provider takes only about 33 of the decoder's 5,908 steps, and the decoder was no faster.

This Mac is too slow for it by the rule (1.3 times real time, and 12 GB), so it gets Kokoro unless somebody asks for Chatterbox.

The conditioning needs the first 6 seconds of the voice's clip. With 4 seconds the model lost its place and babbled on after the sentence: 65% of words wrong.

### Pitch of short sentences

40 sentences of one to four words and 20 longer ones, each said with three seeds. The voice's usual pitch is 203 Hz, the middle of the longer ones. A sentence strays when the middle pitch of its voiced parts is more than 3 semitones from that.

| | Before the guard | With it |
|---|---|---|
| Short ones that stray (of 120) | 27 (22%) | 20 (17%) |
| of those, deeper | 3, none by more than 4 | 0 |
| More than 7 semitones higher | 8 | 0 |
| Time until a short sentence's sound is ready (mean) | 1.48 s | 1.62 s |
| Long ones that stray (of 60) | 1 | 1 |

- **Short ones stray upwards.** A short sentence in this voice almost never comes out deeper.
- **The guard** says a short sentence again, up to three tries, when it is more than 3 semitones deeper or more than 7 higher, and keeps the closest. It did so for 10 of the 120. Each new try costs more than a second, so trying again for everything past 3 semitones would add about 0.4 s on average. The limit set for it was 0.15 s; this adds 0.14 s.
- **The decoder adds noise of its own.** The same tokens decoded six times ran from 228 to 295 Hz. So a sentence does not sound the same twice, and how it comes out is partly luck.
- **Brightness** (the middle of the spectrum, against the long ones' 1.4 kHz): nineteen in twenty long sentences are within 0.76 to 1.18 of it, short ones within 0.80 to 1.54. The guard does not look at it.

To measure again: `DOODLE_CHATTERBOX=<the model's folder> DOODLE_PITCH=<a file> heavy cargo test --release -p doodle-speech -- --ignored the_pitch_of_many_sentences`.

## Which speech model

`heavy --max 60 scripts/eval words --libri <test-clean>` runs every speech to text model over the same clips: technical talk in several `say` voices with a pause in the middle, the same with a fan on, and 100 clips of LibriSpeech test-clean (CC BY 4.0, fetched from openslr.org and kept out of the repo). Each model is scored twice, reading each pause's sound alone and reading the whole remark again.

Wrong words out of a hundred, and the time for the last reading (middle / the slowest in ten), on an M-series Mac mini with other work running, 28 December 2026:

| Model | Reads again | LibriSpeech | Technical | With a fan | Last reading |
|---|---|---|---|---|---|
| SenseVoice (the old way) | no | 4.8 | 7.9 | 7.8 | 76 / 155 ms |
| SenseVoice | yes | 4.4 | 4.5 | 6.8 | 117 / 295 ms |
| Parakeet Unified 0.6B | yes | 1.9 | 2.0 | 2.3 | 145 / 334 ms |
| Parakeet TDT 0.6B v2 | yes | 2.4 | 2.3 | 2.9 | 143 / 317 ms |
| Parakeet 110M | yes | 2.6 | 3.6 | 5.2 | 51 / 106 ms |

The made-up voices aren't people, and the sentences are our own. LibriSpeech is people reading books aloud, so a real room will be worse.

## Judging pictures

Code finds what code can find. For "is this a good diagram?" there are two more steps:

- **Explain it back.** A model that sees only the picture, not the request, describes what it shows. That's compared with what was asked: which parts and connections came through, which are missing, which are wrong.
- **Side by side.** The old and the new picture are shown without saying which is which, in both orders, and the model picks the clearer one. We check the judge against a person's choices on a small set before we trust it.

The judge is never the model that drew it.

## When it runs

- **On every commit:** the quick ones without models, in seconds.
- **Before anything is merged:** the cases with real speech models, for the parts it touches.
- **Before a release:** everything, with real Claude. It uses up the owner's allowance, so it runs once on purpose, with a fixed set of cases. Each case runs three times.

**The voice and the hearing can only get better.** `scripts/speech-gate` runs in the release workflow and stops it if the code or the models behind either one changed and nobody has compared them since. The comparison is `scripts/eval hearing` (about 90 minutes) and `scripts/eval voice` (about ten). Each one approves its part only when no score got worse than the version before by more than runs of one version differ among themselves. Scores that got worse aren't kept, so they can't become the new normal. What it can't tell is whether you like the voice, or how it does with real people in a real room.

Two versions are compared on the same clips only. The clips are made with `say`, and it doesn't always make the same ones: on 31 December beta 11 looked worse than beta 10, until beta 10's own code got the same scores on the new clips. So the table keeps a fingerprint of the clips, and `scripts/eval hearing --before CHECKOUT` marks one set of recordings with both versions' turn-taking.

The scores live in the repo as a small table for each version. `scripts/eval` runs them and says plainly what got better, what got worse and what is too close to call.
