# Scores for drawing, seeing and checking

Run them with `scripts/eval drawing`, `scripts/eval seeing` and `scripts/eval checking`. They use no model, and the same cases run as ordinary tests, so a change that does worse doesn't get committed. See [how we know it's good](../evals.md).

## Second build, 28 December 2026

**Drawing.** Four fixed plans, two kept apart.

| Case | Half | Faults | Arrows right | Old things moved | Drawing past the words | Look, tokens |
|---|---|---|---|---|---|---|
| Instagram | practice | 0 | 10 of 10 | 0 px | 0.75 s | 165 |
| Video upload, in areas | held out | 0 | 5 of 5 | 0 px | 1.65 s | 85 |
| Order states | practice | 0 | 5 of 5 | 0 px | 0.72 s | 81 |
| Small edits | held out | 0 | 2 of 2 | 0 px | 0.33 s | 37 |

**Seeing.** Nine drawings made by a script, each neat and messy with ten seeds: 180 readings.

| | Named right | Guessed wrong | Time and size of one telling |
|---|---|---|---|
| First try | 160 of 180 | 20, all the sketch of a phone | 0.5 ms, about 13 tokens |
| Now | 180 of 180 | 0 | 0.5 ms, about 11 tokens |

**Checking.** Twelve tidy boards, and the same boards with one fault planted, six kinds.

| Faults found | False alarms | "Move" fixes that worked when followed | Time |
|---|---|---|---|
| 72 of 72 | 0 of 12 | 24 of 24 | 1.3 ms a board |

## What this doesn't show

- Scripted strokes aren't a person's hand. The held-out half is the same nine shapes with other random shaking, so it says little about drawings nobody thought of. The perfect score means these cases are now easy, not that reading is solved.
- The planted faults are ones the rules were written for.
- "Drawing past the words" assumes a voice at three words a second.
- Token counts are four characters to a token.
- Nothing here asks whether a diagram is a good one. That needs the judging in [evals](../evals.md), which comes with the diagrams build.
