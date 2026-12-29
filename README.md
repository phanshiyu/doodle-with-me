<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img src="assets/logo.svg" width="180" alt="A green marker with a big grin, tipping its cap over a scribble">
  </picture>
</p>

<h1 align="center">doodle-with-me</h1>

<p align="center"><strong>Give your agent a pen. It takes two to come up with more crap.</strong></p>

You talk. Your coding agent talks back. You both scribble on the same whiteboard until the bad idea turns into a slightly better one.

https://github.com/user-attachments/assets/18ad3a91-9ef0-4d5e-8322-472a50767a2c

<p align="center"><sub>Claude drew this in a real call. We trimmed the pauses, tidied one label and dropped two calls that bounced. The person is also a robot. Long story.</sub></p>

> **Status:** beta. It talks, it listens and it draws proper diagrams, with arrows that go somewhere. It still mishears you, and the notes and the plan at the end aren't built yet. We have our priorities.

## What happens

- You tell your agent "doodle with me". A whiteboard opens, and now you're on a call with it.
- It has read your code, so it can draw the mess you already have.
- It uses the skills you already have. Got one for system design? It'll have opinions about your database too.
- You circle something and say "put it here". It knows where "here" is.
- Your boxes are a mess? Ask it to clean up your drawing. It won't touch your art unasked, and one undo brings your mess back.
- You can cut it off mid-sentence. It shuts up and stops drawing, which is more than most meetings manage.
- You say "mm-hm" and it keeps going, like a person.
- Soon: it keeps notes on what you decided, what you binned and what you're both avoiding, and hands you a proper plan at the end. That part won't be stupid.

## Getting it

It's a beta, so things will break. Bring a helmet:

```sh
npx doodle-with-me@beta
```

It shows you what it's about to add to Claude Code and asks before touching anything. Then it downloads about 1.4 GB of ears and voice. `npx doodle-with-me@beta check` tells you what's broken, `remove` makes it all go away. Macs with Apple chips only, for now.

Don't want a little server moving in every time you log in? `npx doodle-with-me@beta --stdio` makes Claude Code start the program itself, like it's 2025.

It uses the agent you already have, starting with Claude Code, so there's no extra API key. Your voice stays on your computer. Your words go to your agent, the same as if you had typed them.

## The serious bits

- [How it should work, and what we measured](docs/concept/README.md)
- [Architecture](docs/architecture.md)

The board is [Excalidraw](https://github.com/excalidraw/excalidraw), which is excellent and not our fault.
