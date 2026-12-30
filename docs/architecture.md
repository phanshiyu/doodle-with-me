# How it's put together

Three programs work together, plus your agent. Each has a drawing of its parts and which part may use which: [the app](../app/architecture.mmd), [speech](../speech/architecture.mmd) and [the board](../board/architecture.mmd). `driftwall lint` fails if the code breaks a drawing.

## The pieces

- **The app** runs the call. A small server on your computer, started when you log in, starts one for each agent session, and it quits when the session does. With `setup --stdio` your agent starts it itself. Until you ask for a whiteboard, it does nothing. Run by you, it also does setup, check, remove and the list of saved calls.
- **Speech** listens and talks. It's a separate program, so if it crashes, your call and your drawing survive and the app starts it again. You can swap its models by name.
- **The board** is the page in your browser: Excalidraw, plus the call.
- **The hook** is a tiny command your agent runs before each thing it does. It asks the app, "did they say something?" That's how you can interrupt an agent that's busy.

## Starting

Your agent opens the board and you click **Join**. Browsers won't turn on the microphone or play sound until you click something.

## You talk, it answers

1. The board sends your voice to the app, and speech turns it into words.
2. When you've been quiet long enough, your agent gets the words, plus whatever you drew or pointed at since 5 seconds before you started.
3. Your agent answers one sentence at a time. Each sentence says what to draw and on which word.
4. The board plays the voice and moves the pen together.

If you say nothing for 90 seconds, your agent checks in with the app and goes back to listening. Claude Code gets impatient at 2 minutes.

## You cut in

1. You make a sound. The voice goes quiet and the pen pauses.
2. If it was just "mm-hm", they carry on.
3. If you're really talking, they stop, and the half-drawn box goes away.
4. Your agent finds out what you said, and how much of its own sentence you heard.

You never have to repeat yourself, and your agent never hears the same thing twice. Once a sentence is stopped, none of it comes back. [We checked these rules with a model](../models/README.md).

## Whose drawing is it

- Your agent reads the board as [a small map made of text](text-map.md).
- Your agent can only change what it drew. If you edit one of its shapes, that shape is yours.
- Cmd+Z undoes your changes, never your agent's.
- Reload the page and the board comes back.
- If the connection drops, the newest version of each shape wins.
- An idea counts as rejected only after your agent has read it back and you've answered.

## Staying safe

- The page works on your computer only. Its link works once, and it loads nothing from the internet.
- Your voice is never saved. Your words, the board and the notes are, in `.doodle-with-me/` inside your project. The folder has its own `.gitignore` that hides everything in it, so nothing gets committed by accident and we never touch yours.
- The app writes nowhere else. Your agent writes the plan itself and asks permission the way it always does. Setup changes your Claude Code settings only after showing you what and asking.
- Your agent is told which words are yours and which text was just sitting on the board, so a pasted note can't boss it around.
- Speech models come from fixed addresses, and we check every file before using it.

## Not sure yet

- **Two agents at once.** If you have two sessions open, does your "stop" reach the right one?
- **Echo.** Will it hear itself through your speakers? Browsers differ, so we'll try Chrome, Safari and Firefox.
- **Speed.** Planning the drawing along with the sentence might make it slower to start talking.

## How we test

The parts that make decisions never look at a clock or touch a microphone, so we can test them in milliseconds. We also play recorded sound through the whole thing, and the app and the board check the same example messages so they can't drift apart.

Two pieces sit outside the drawings: `npm/`, which `npx` runs to put the programs in a place that stays, and `skill/`, which teaches your agent some phone manners.

## What gets installed

- `~/Library/Application Support/doodle-with-me/`: the two programs (`bin/`), the speech models (`models/`), a note of what setup did and dated copies of the settings it changed.
- A login item (`~/Library/LaunchAgents/`) that starts the small server, and its secret. Not with `--stdio`.
- In Claude Code, for all your projects: the tools (`claude mcp add --scope user`), a hook on `PreToolUse` and `SessionStart`, permission for the tools so they don't ask each time, and the skill.
