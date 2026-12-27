# Third build: notes, and a plan at the end

A good call ends with something you can use. This build keeps track of what you agreed while you talk, and turns it into a plan. It comes after [the second build](slice-2.md).

## Notes on the side

- A panel on the board has three lists: **Decided**, **Dropped** and **Still open**. Each note is one short line.
- Your agent writes them as you talk, with a tool: `note { list, text, id? }`. Giving an `id` changes, moves or removes a note. It never has to stop talking to do it.
- You can edit, move or delete any note by hand. Your version wins, and your agent is told.
- A note can point at things on the board. Tap it and the board shows them.
- On a phone the panel is folded away behind a button that shows how many notes there are.

## What counts as agreed

- Something is **decided** or **dropped** only after your agent said it back and you answered. Until then it sits under Still open, marked "checking".
- "Yeah" while your agent is still talking is just listening. "Yeah" after it finished is an answer.
- If you change your mind, the old note isn't wiped: it moves to Dropped with the reason, if you gave one.

## Ending

1. When you say you're done, your agent reads the notes back, a few at a time. You can fix any of them.
2. If something is still open, it says so once. You decide whether to settle it now.
3. It asks where the plan should go. Your agent writes the file itself, the way it writes any file, so its usual permissions apply.
4. The plan has: what we're building and why, what was decided, what was dropped and why, what's still open, the diagram, and the steps to build it. Nothing goes in that wasn't said or drawn. Anything your agent adds itself is marked as its own suggestion.
5. The diagram is saved as an Excalidraw file and a picture beside the plan. If the project uses `architecture.mmd`, it offers to draw one of those too.
6. Hanging up without a plan is fine. The notes and the board are kept, and "carry on with our last doodle" opens them again.

## Carrying on later

- `start { continue: true }` opens the last call of this project, with its board and notes. Your agent gets the notes and the list of what's on the board.
- Calls are kept until you delete them. `doodle-with-me calls` lists them with their size and date, and deletes the ones you pick.

## Done when

- Somebody plans a small feature on a real call and the plan matches what was said, checked line by line against `words.jsonl`.
- A changed mind, an open question and a plain "yeah" each end up in the right list.
- Closing the page, a crash and a new session each keep the notes.
