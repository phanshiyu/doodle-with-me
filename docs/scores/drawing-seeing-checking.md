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

**Seeing.** Ten drawings made by a script, each neat and messy with ten seeds: 200 readings.

| | Named right | What was wrong |
|---|---|---|
| First try, nine drawings | 160 of 180 | a hand-drawn sketch of a phone was read as a circle and some lines |
| An arrow whose head doubles back, added after a real call | 4 of 20 | read as "a drawing" |
| Now | 200 of 200 | |

One telling takes about 0.5 ms and is about 12 tokens.

**Checking.** Twelve tidy boards, and the same boards with one fault planted, six kinds.

| Faults found | False alarms | "Move" fixes that worked when followed | Time |
|---|---|---|---|
| 72 of 72 | 0 of 12 | 24 of 24 | 1.3 ms a board |

## From three real calls with Claude Code

Sonnet at low effort, with a scripted voice instead of a microphone. One run of each, so these are single observations and not scores.

| | Seen |
|---|---|
| Things drawn in a sentence | 1 or 2 when designing; 3 when asked for three boxes |
| Drawing past the words | at most 0.4 s |
| Picture of a word written by hand | about 215 by 130 pixels, 40 to 60 tokens; letters 40, 22 and 13 pixels tall were all read, the smallest with a question |
| Picture of the whole board | 800 by 310 to 500 pixels, 330 to 530 tokens |
| `look` | under 0.1 s when the pen is done; up to 10 s when it waits for drawing |

## What this doesn't show

- Scripted strokes aren't a person's hand. The held-out half is the same ten shapes with other random shaking, so it says little about drawings nobody thought of. The perfect score means these cases are now easy, not that reading is solved.
- The planted faults are ones the rules were written for.
- "Drawing past the words" assumes a voice at three words a second.
- Token counts are four characters to a token.
- Nothing here asks whether a diagram is a good one. That needs the judging in [evals](../evals.md), which comes with the diagrams build.
