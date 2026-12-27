# doodle-with-me: how it should work

*Draft, 27 December 2026. Nothing here is built except the tests and the concept video.*

[Watch the concept video](concept.mp4) (90 seconds, scripted, with generated voices).

You're about to build something and want to think it through first. You open a whiteboard with the coding agent you already use, and you talk. It has read your code. It sketches while it speaks, you sketch over it, and either of you can cut in. When you're done, it reads back what you decided and writes the plan.

## What a session is like

1. In Claude Code you say "let's whiteboard this". A page opens in your browser with an Excalidraw board and an open call.
2. The agent reads the code that matters, then draws what is there today. It draws the way you would: drag out a box, type a word in it, pull an arrow across.
3. You talk and draw too. Circle a gap and say "put it here", and it knows where "here" is.
4. Cut in whenever you like. The voice and the pen stop together, and the agent knows how far it got. A "mm-hm" doesn't stop it.
5. Notes at the side collect what you decided, what you rejected and what is still open.
6. The agent reads the notes back. If you agree, it writes a short plan and an architecture diagram into your repository.

## Getting it

```sh
npx doodle-with-me
```

The first run adds a skill to your coding agent and downloads the speech models. After that you ask your agent for a whiteboard and the page opens. There's no account and no extra model API key, because the agent in your session does the thinking. The page is served to your own machine only.

Speech is recognised and spoken on your machine, so your voice stays there. What you say reaches your agent's provider as text, as if you had typed it.

## How it fits together

| Part | Its job |
|---|---|
| Board page | The Excalidraw editor, the call bar, the notes, the microphone and the speaker. The browser cancels the echo, so the agent doesn't hear itself. |
| Local app (Rust) | Runs the call. It decides whose turn it is, guides the agent's pen and stops voice and pen when you cut in. |
| Speech (Rust, its own process) | Hears when you start and stop, turns your words into text and makes the agent's voice. |
| Agent tools | How the agent takes part: listen, say, draw, point, look at the board, note a decision. |
| Skill | Teaches the agent to talk in short sentences, keep words off the board, ask questions, and never read code or paths aloud. |

The agent says what it wants, such as "a box called Queue, to the right of API". The app works out the position and draws it stroke by stroke. The agent never moves or deletes what you drew, and undo treats its changes and yours separately.

## What we measured

We compared two ways to connect the agent, with six scripted lines per model, one run each, on Claude Code 2.1.330 at low effort. There was no microphone or voice in these tests.

| | Agent joins from your own session, through tools | Our app starts Claude Code and streams its words |
|---|---|---|
| First sentence ready, Sonnet 5.6 | 1.4 s (slowest 1.6) | 1.6 s (slowest 5.3) |
| First sentence ready, Opus 5.6 | 1.6 s (slowest 2.8) | 1.6 s (slowest 2.7) |
| Answer after "stop" during a 6-second command | 7.3 and 7.7 s | 1.5 and 1.7 s |

The figures in the first two rows are medians. The slowest ones came mostly from turns where the agent drew before it spoke.

Hearing that you have finished and starting the voice should add about 0.4 s, going by an earlier voice project of ours. That makes a pause of about 2 s. People usually leave 0.2 to 0.7 s, so you'll notice it.

**We suggest joining your own session.** It's as quick, and the agent keeps everything it already knows about your work. Its weakness is the last row: a session hears you only between commands. The voice and the pen would still stop at once, because the app controls them, but the answer waits. So the skill should hand slow work to a background agent and keep the one you're talking to free. We haven't tested that yet.

## The first version

One board, one person and one agent, on one computer, with Claude Code first. It has no accounts, sharing or cloud, and doesn't support several agents.

It's ready when:

- the usual pause before an answer is 2 s or less, measured from a real microphone to a real speaker
- the voice drops within 0.3 s when you make a sound, and voice and pen stop within 0.6 s when you cut in
- "mm-hm", a cough or a pause to think doesn't stop or start a turn
- nothing you drew is ever changed by the agent
- the plan matches the notes, with open questions still marked open

## Things to settle on the way

- **Memory.** Speech models need several hundred megabytes at least. On a computer that already runs some, sharing them or loading a second set needs a decision.
- **Excalidraw's dependencies.** The editor is MIT licensed. `npm audit` lists 12 packages with known problems in version 0.18.1's install, 9 of them rated high. Most come in through its Mermaid import, which we'd leave out if the editor allows it.
- **Talking over each other.** Recognising words while both sides speak is still hard, and headphones will help.
- **Licences.** The project itself would be MIT. Each speech model has its own terms, which need a check before we ship or download it for anyone.

## Next steps

1. ~~Agree on the feel, using the concept video.~~ Done.
2. ~~Pick a name and a logo.~~ Done: doodle-with-me, and the marker tipping its cap.
3. ~~Draw up the architecture as a contract and have it reviewed.~~ Done.
4. Build the thinnest real session: talk, hear an answer, see one box drawn, cut in.

## Credits for the video

The board is [Excalidraw](https://github.com/excalidraw/excalidraw) (MIT). Both voices are generated: Claude's with Chatterbox Turbo by Resemble AI, and the person's with ZONOS3-Mini by Zyphra. Nobody real is speaking.
