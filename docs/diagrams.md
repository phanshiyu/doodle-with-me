# Drawing anything

Boxes and arrows aren't enough to design something real. Your agent should be able to sketch all of Instagram with you: the parts, the order things happen in, the data, the screens. This is built right after the drawing in [the second build](slice-2.md), on the same foundations.

## What it can draw

| Diagram | What's in it |
|---|---|
| Architecture | parts with a fitting shape (person, phone, browser, service, database, queue, cache, storage, cloud), areas around them that can sit inside each other, labelled arrows, one way or both, solid or dashed |
| Sequence | who takes part, messages in order, replies, "if" and "repeat" areas, notes, somebody calling itself |
| Data | tables with columns and keys, and how they connect: one to one, one to many, many to many |
| Flow and states | steps, decisions with a label on each way out, start and end, loops back |
| Time | a timeline or a row of steps with dates |
| Screens | a phone or browser frame with bars, buttons, fields, lists, pictures and text |
| Comparison | a grid, a two by two, a list of pros and cons |
| Anything else | freehand strokes, curves, polygons, brackets, big arrows, emoji and text, placed freely |

The last row matters most: when no kind of diagram fits, your agent can still draw it.

## How it works

- Your agent says what belongs together, not where every pixel goes. The app does the placing: it lines things up, keeps arrows short and uncrossed where it can, and leaves room for the labels.
- Your agent can take over when it wants something in a particular spot: "above", "in the same row as", "bigger", or an exact place.
- It grows while you talk. Adding something moves as little as possible, so you don't lose your bearings. Things that have to move glide there.
- What you drew or moved stays where you put it. The rest is arranged around it.
- Several diagrams fit on one board, each with a title. "Go back to the first one" moves the view there, and "zoom into the feed service" starts a new one linked to it.
- Colours mean something and stay the same through a call. Text is readable on a phone when you're zoomed in, in light and dark.
- Everything is made of ordinary Excalidraw shapes, so you can change all of it by hand and take it with you.

## One thing at a time

Your agent explains while it draws, like a person at a whiteboard. The board never changes in big jumps.

- Each sentence draws what it talks about: usually one or two things, never more than three. Each appears on the word that names it. The app holds to this, however much the agent asks for at once.
- Nothing is drawn without words, apart from small fixes.
- The agent can tell the app the whole plan at the start, so there's room for what comes later and little has to move. The plan stays invisible. A part shows up only when a sentence gets to it.
- After each part there's room for you to say something. If you cut in, what hasn't been drawn yet waits, and the plan can change.
- Changes go the same way: one move, one removal, one new thing at a time, said aloud. When something has to shift to make room, only its neighbours move, slowly enough to follow.
- If a change would turn most of the board around, the agent asks first, or starts a new drawing beside the old one.

## Changing it

"Split that in two", "swap these", "put a cache in front", "delete everything about payments", "make this async": the agent changes what's there and doesn't start over. An arrow whose end is deleted goes too. Undo for you stays yours.

## Checking it

Most of this comes from [Bloodshot](https://github.com/anomalyco/bloodshot) (MIT), a film studio that agents drive with code. It never relies on the agent noticing a mistake in a picture. It checks with plain code first and looks second. We do it in the same order:

1. **Before the pen moves.** The app knows where everything will go, so it checks the plan first: things on top of each other, labels that don't fit, arrows through shapes, loose ends. It fixes what it can by itself. You never see most mistakes, and it costs the agent no time.
2. **After it's drawn.** The same checks run on what is really on the board, with your changes in it. They also know each kind of diagram: a message with no receiver, a table that connects to nothing, a decision with one way out, an empty area.
3. **A list that says what to do.** Each problem names the rule, the things involved, where it is and a way to fix it: "Cache and Queue overlap by 40, move Cache right". All of them come at once. No problems means it says "clean".
4. **Then the picture**, for what code can't judge: does it look right, does it say what was meant? The whole board first, then a close-up of one part: `look { at: "Feed service", picture: true }`.
5. **What changed.** `look { since: "last" }` lists what is different from the last look, so the agent can tell whether its fix did what it wanted and nothing else.

The agent is also taught to say to itself what it expects to see before it looks, and not to claim it checked something it didn't.

## Done when real Claude can do these on a call

Each one is judged from the picture by a model that didn't draw it, and by a person:

1. Design Instagram: at least 20 parts in areas, posting a photo, the home feed, stories, and a cache and queues where they belong. Then change it: "now make it work for a hundred times more people".
2. Design TikTok's video upload and its "For You" feed, with a sequence diagram of an upload from phone to playback.
3. The tables behind Instagram's posts, likes, follows and comments.
4. The states an order goes through, with a cancelled and a refunded way out.
5. A sketch of the app's home screen, and what happens when you tap like.
6. Something odd: a map of a small town, a cat, a pie cut in five.

It passes when nothing overlaps or is cut off, every arrow joins the right things, the names are right, a stranger can explain it back, and Claude never went quiet for more than a few seconds to draw it.
