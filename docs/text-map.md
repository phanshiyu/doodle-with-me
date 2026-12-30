# The text map

Your agent sees the board as a small map made of text. The same board always gives the same map. It can still ask for a picture, for handwriting, sketches and looks.

```
a Browser
b Login service
c User store
database: c
  A B C
1 a b .
2 . c .
arrows: a>b>c
off: nothing
```

- **Small letters are things.** A name is sent once, when the thing first appears or gets new words. After that only its letter comes. A letter stays with its thing for the whole call and is never used again for another.
- **Capitals are columns, numbers are rows.** They're the same cells the agent draws with, so `C1` above is free.
- `a>b>c` is an arrow from a to b and one from b to c. `b>c,d` is one from b to each.
- **`off:`** says what's wrong: things on each other, words that don't fit, an arrow through a box, a thing too high or low for its row.

## Does it work?

We made up 20 boards with 10 to 60 things, and asked Claude 11 questions about each: what's left of this, which cells are free, how do you get from here to there, what overlaps. Then we compared its answers with the right ones. 30 December 2026, low effort, one run each, on boards the format was not tuned on:

| How it saw the board | Right, Sonnet | Right, Opus |
|---|---|---|
| Names in the grid | 219 of 220 | 220 of 220 |
| Letters, names just sent | 219 of 220 | |
| Letters, names sent earlier and everything moved since | 215 of 220 | 218 of 220 |
| Picture, 800 pixels | 213 of 220 | 217 of 220 |
| The old list | 206 of 220 | |
| Nothing (guessing) | 32 of 220 | 32 of 220 |

The old list lost most of its points on one question: it never said what stands out of line.

What each costs, in Claude's own token counts:

| Things | Map, names known | Map and names | Picture | The old list |
|---|---|---|---|---|
| 10 | 84 | 162 | 547 | 672 |
| 20 | 124 | 294 | 463 | 1259 |
| 30 | 162 | 428 | 459 | 1776 |
| 60 | 301 | 872 | 429 | 3358 |

The picture and the list include about 15 to 40 tokens of explanation. The map's explanation was about 130 in the test; in the app it is sent once, with the tool.

**What this doesn't show.** The boards were made by a script with straight arrows and boxes of one size. The pictures were drawn by the test, not by Excalidraw. Each was asked once.
