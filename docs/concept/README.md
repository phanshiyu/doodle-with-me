# The idea

*27 December 2026. This was written before any code.*

You're about to build something and want to talk it through first. So you open a whiteboard with your coding agent and just talk. It has read your code. It draws while it speaks, you draw on top, and either of you can butt in. At the end it reads back what you agreed and writes the plan.

[Watch the video](concept.mp4). It's 90 seconds and scripted, and nobody in it is real.

## What it's like

1. You say "let's whiteboard this". A board opens and you're on a call.
2. Your agent draws what you have today: a box, a word in it, an arrow.
3. You circle a gap and say "put it here". It gets what "here" means.
4. You interrupt and it stops, voice and pen. You say "mm-hm" and it doesn't.
5. Notes on the side keep track of what you decided, what you dropped and what's still open.
6. It reads the notes back. If you're happy, it writes a short plan and an architecture diagram.

## Getting it

This will be the whole install:

```sh
npx doodle-with-me
```

You don't need an account or another API key, because your own agent does the thinking. Your voice stays on your computer. What you say goes to your agent as text, as if you'd typed it.

## Is it fast enough?

We timed Claude Code with six scripted lines and no microphone. There were two ways to do it: let your own session join the call, or have our app start a new Claude Code session.

| | Your own session | A session we start |
|---|---|---|
| First sentence ready, Sonnet 5.6 | 1.4 s (slowest 1.6) | 1.6 s (slowest 5.3) |
| First sentence ready, Opus 5.6 | 1.6 s (slowest 2.8) | 1.6 s (slowest 2.7) |
| Answers "stop" during a 6-second command | 7.3 and 7.7 s | 1.5 and 1.7 s |

The times in the first two rows are the middle ones of six, from one run each, on Claude Code 2.1.330 at low effort. Hearing you and starting the voice should add about 0.4 s. So expect a pause of about 2 seconds. A person takes 0.2 to 0.7, so you'll notice.

**We're going with your own session.** It's just as quick, and it already knows what you're working on. The catch is the last row: a busy agent only hears you between commands. The voice and pen still stop right away, but the answer has to wait. So we'll teach it to hand slow work to a helper and stay on the call. We haven't tried that yet.

## The first version

It's for one person with one agent, one board and one computer. Claude Code comes first.

It's done when:

- it usually answers within 2 seconds, with a real microphone and speaker
- it goes quiet within 0.3 seconds of you making a sound, and stops within 0.6 if you're really cutting in
- "mm-hm", a cough or a pause to think doesn't confuse it
- it never changes your drawings
- the plan says what you agreed, and what's still open stays open

## Things that might bite us

- **Memory.** Speech models are big, which hurts on a small computer.
- **Excalidraw's baggage.** `npm audit` flags 12 packages that come with version 0.18.1, 9 of them as high. Most were there for a Mermaid feature we don't need. We've left it out, and `npm audit` now finds nothing.
- **Talking at the same time.** Computers are still bad at this. Headphones help.
- **Licences.** Ours is MIT, but every speech model has its own rules. We'll check them before we hand any out.

## Credits for the video

The board is [Excalidraw](https://github.com/excalidraw/excalidraw) (MIT). Claude's voice comes from Chatterbox Turbo by Resemble AI, and the person's from ZONOS3-Mini by Zyphra.
