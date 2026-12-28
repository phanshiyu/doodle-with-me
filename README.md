<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img src="assets/logo.svg" width="180" alt="A green marker with a big grin, tipping its cap over a scribble">
  </picture>
</p>

<h1 align="center">doodle-with-me</h1>

<p align="center"><strong>Give your agent a pen. It takes two to come up with more crap.</strong></p>

You talk. Your coding agent talks back. You both scribble on the same whiteboard until the bad idea turns into a slightly better one, and then it writes the plan down before anyone forgets.

> **Status:** there's a logo and [a video](docs/concept/concept.mp4). It talks, it listens and it can draw a box. One kind of box. The installer is written but not published. We have our priorities.

## What happens

- You tell your agent "doodle with me". A whiteboard opens, and now you're on a call with it.
- It has read your code, so it can draw the mess you already have.
- You circle something and say "put it here". It knows where "here" is.
- You can cut it off mid-sentence. It shuts up and stops drawing, which is more than most meetings manage.
- You say "mm-hm" and it keeps going, like a person.
- It keeps notes on what you decided, what you binned and what you're both avoiding.
- At the end you get a proper plan. That part isn't stupid.

## Getting it

Not on npm yet. When it is:

```sh
npx doodle-with-me
```

It shows you what it's about to add to Claude Code and asks before touching anything. Then it downloads about 330 MB of ears and voice. `npx doodle-with-me check` tells you what's broken, `remove` makes it all go away. Macs with Apple chips only, for now.

It will use the agent you already have, starting with Claude Code, so there's no extra API key. Your voice will stay on your computer. Your words will go to your agent, the same as if you had typed them.

## The serious bits

- [How it should work, and what we measured](docs/concept/README.md)
- [Architecture](docs/architecture.md)

The board is [Excalidraw](https://github.com/excalidraw/excalidraw), which is excellent and not our fault.
