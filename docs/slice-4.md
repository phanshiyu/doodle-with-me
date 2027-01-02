# Fourth build: install it with one command, use it from your phone

This is the last step before the first release. It comes after [the notes and the plan](slice-3.md).

## Installing

```sh
npx doodle-with-me
```

1. It gets the program made for your computer, from the same npm release. No install scripts run, and nothing is built on your machine.
2. It shows what it will add to Claude Code, and asks once: the tools, the hook that lets you cut in, permission for the tools (a call can't stop for a yes at every sentence), and the skill that teaches your agent some phone manners. It keeps a dated copy of any settings file it changes.
   `setup --voice chatterbox` or `--voice kokoro` picks the voice and is kept across updates; `--voice auto` goes back to letting it choose. By itself it uses Chatterbox on a computer with 12 GB or more that makes a sentence at 1.3 times the speed it is spoken or faster, and Kokoro otherwise. `check` says which voice runs and why.
3. It downloads the speech models, about 1 GB, from fixed addresses. Each file is checked against its known fingerprint before it's used. A broken download carries on where it stopped.
4. It says it's ready. In Claude Code, say "doodle with me".

Also:

- `npx doodle-with-me check` tries everything and says what is wrong in plain words: microphone, speaker, models, espeak-ng (unless you chose Chatterbox alone), Claude Code, the hook.
- `npx doodle-with-me remove` takes out all of it, and only what it added. It asks before deleting models and saved calls. It can only offer the calls saved in the folder you run it in; the others stay with their projects.
- If nothing else has touched your `settings.json` since setup, remove puts it back byte for byte. If something has, it takes out only our entries and says so. `~/.claude.json` is written by the `claude` command, so its layout may differ.
- `npx doodle-with-me calls` lists the calls saved in this project and deletes the ones you pick.
- Running it again updates it. It never touches anything else in your settings.
- espeak-ng turns words into sounds for the voice. It has a licence we can't ship under (GPL), so the installer says how to get it, and offers to run `brew install espeak-ng` for you.
- Before each model is offered, somebody has read its licence. The installer shows the name and the licence of each.

macOS on Apple chips comes first. Anywhere else it says so and stops.

## How Claude Code reaches it

```sh
npx doodle-with-me            # a small server on your computer
npx doodle-with-me --stdio    # Claude Code starts the program itself
```

The server is the usual way. It also works where a company lets Claude Code reach tool servers at an address on your own computer but not start one.

- macOS starts the small server when you log in, and may show a "background item added" notice. It listens on 127.0.0.1 only. Setup gives Claude Code its address and a secret. The hook and the skill are the same either way.
- The server writes a small log, and so does each app it starts: `~/Library/Logs/doodle-with-me/doodle-with-me.log`, 1 MB, with one older file, for you only. It holds steps, versions, errors and the loudness of the microphone as numbers, never a word or a drawing. `doodle-with-me check` names it and prints its last warnings. [More](whose-turn.md).
- The server is only a door. For each Claude Code session it starts the ordinary app, in the folder that session is in, and passes messages along. macOS itself says which process is calling and where it is, so nobody has to be trusted to say so. The app ends when its session does.
- It turns away anything without the secret, anything a web page sends (`Origin`), and any name but 127.0.0.1 and localhost.
- The secret is in a file only you can read, and in Claude Code's own settings.
- A long wait keeps showing signs of life, because Claude Code gives up on a silent answer after a minute.
- `--stdio` is for people who'd rather not have a server start at login. Switching to it stops the server and deletes its login item and secret. `--http` switches back.
- Your choice stays through updates, with the address and the secret. If you set up an older version and never chose, updating moves you to the server, and setup says so before it asks.
- If macOS or a company policy refuses the login item, setup says so, puts back what was there and gives you the `--stdio` command.
- `remove` and `check` work either way.

This is for a policy that allows such addresses. If yours forbids tool servers altogether, it isn't a way round that.

## From your phone

Off unless you turn it on, for one call at a time.

1. On the board, press **Use my phone**. Nothing listens on your network before that.
2. A square code appears. Point your phone's camera at it, and the call moves to the phone. The board on the computer says so.
3. The code works once and runs out after two minutes. Hanging up closes the door.

How it stays safe:

- It's always HTTPS, because phones refuse the microphone without it. The app makes a certificate for itself. The first time, your phone warns you that it doesn't know it; the page explains what to tap. If you have your own certificate, `--cert` and `--key` use that, and there's no warning.
- It only answers private network addresses, so your home network and your VPN.
- The same checks apply as on the computer: the one-time code, the cookie, the right address, the right page.

`--remote`, for SSH tunnels, stays.

Known on phones, for later: right after you've moved the board with your fingers, the first tap on a tool can do nothing. The second works. Measured in Chrome on 28 December 2026: 36 of 50 first taps missed within half a second of a swipe, none of 25 without one. Nothing you draw is lost.

## Asking for it in words

The skill makes these work without anybody reading a manual: "doodle with me", "let's whiteboard this", "call me about this", "carry on with our last doodle".

It also teaches the agent the manners the first calls showed it needs: short sentences, draw while talking, look at the board, hand slow work to a helper, stay silent when a sound made no sense.

## Before the first release

- A clean user account on this Mac installs it, makes a call, and removes it, and nothing is left behind.
- The full call test passes with real Claude: noise, drawing, seeing, notes, plan.
- The memory it takes is measured with everything running, and fits in 8 GB next to Claude Code and a browser.
- The README has a real recording and says plainly what it can't do.
- Licences of everything we ship or download are listed.
- Publishing to npm happens from GitHub with a signed record of where it was built, and only when the owner says go.
