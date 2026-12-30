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

## The text map, 30 December 2026

What one look costs, before and after [the text map](../text-map.md). The first map carries the names; a later one has only letters.

These counts are not the four characters to a token used above. A lone letter is a whole token, so characters would mislead. A token here is each run of letters and digits, plus each punctuation mark. It is an estimate, not the model's count. "Old list" is the earlier reply counted the same way.

| Board | Things | Old list | Map, first | Map, names known |
|---|---|---|---|---|
| Instagram (drawing) | | 354 | 103 | 56 |
| Video upload, in areas | | 194 | 64 | 31 |
| Order states (drawing) | | 188 | 64 | 34 |
| Small edits | | 92 | 24 | 18 |
| Instagram, then 100 times | 53 | 1086 | 374 | 194 |
| TikTok upload and feed | 51 | 1381 | 410 | 160 |
| Tables | 13 | 401 | 205 | 51 |
| Order states (diagram) | 22 | 448 | 152 | 87 |
| Home screen and like | 31 | 687 | 274 | 81 |
| Town, cat and pie | 23 | 399 | 188 | 103 |
| Copies and what splits | 29 | 766 | 286 | 110 |
| Flowchart (browser test) | | 370 | 141 | 75 |
| Sequence (browser test) | | 270 | 114 | 39 |
| Timeline (browser test) | | 188 | 91 | 28 |
| Screen (browser test) | | 244 | 164 | 45 |
| Comparison grid (browser test) | | 277 | 136 | 39 |
| Two by two (browser test) | | 150 | 89 | 29 |
| Seeing: a board after their drawing, mean of 200 | | 66 | 28 | 12 |
| Checking: a faulty board, mean of 72 | | 214 | 40 | 28 |

The faults, joins, movement and timing above did not change. One telling is about 14 tokens by the new count. The tool's description explains the map in 80.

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

- Scripted strokes aren't a person's hand. The held-out half is the same ten shapes with other random shaking, so it says little about drawings nobody thought of. These cases are now easy. Reading isn't solved.
- The planted faults are ones the rules were written for.
- "Drawing past the words" assumes a voice at three words a second.
- Token counts are four characters to a token, except in the text map table.
- Nothing here asks whether a diagram is a good one. That needs the judging in [evals](../evals.md), which comes with the diagrams build.
