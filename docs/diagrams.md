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

## Many of one thing

Copies of the same thing, such as three API servers, are one stack with a count on it: "×3", or "×N" when the number isn't said. It is one thing, with one name, and arrows go to it as one. Changing the count changes only the number. In a plan that is `A@{ shape: procs, label: "API server" }`, or `count: 3` on any shape, and `draw` takes `count` too.

They are drawn apart, inside an area, only to show how work or data is split between them: a load balancer with API 1, 2 and 3, a primary and its replicas, shards A to H, I to P and Q to Z. Then they are the same size, in one even row or column, and the arrows to them don't cross.

## Lists

Requirements, pros and cons and the like are lists: a heading with its lines close under it, left-aligned, in one box that is one thing. Several stand side by side as equal columns. While talking, your agent can add a line, strike one out or reword it, one at a time. In a plan:

```
lists
  list Functional
  - post photos
  - ~~video~~
  list Non-functional
  - 500 million people a day
```

With `draw` it is `{ kind: "list", label, lines }`, then `add`, `strike` or `reword` with `target` and `text` (`reword` also takes `to`).

## Lines that cross

Two arrows that cross at a clear angle are fine when a diagram can't be drawn without it: a plan's answer says so once. Arrows that lie along each other are never fine, and the app tries other ways for the arrow before it gives up on that. In a flowchart, an arrow with no words and a box joined to nothing are told too.

## Faults are errors

What your agent draws must not lie on anything: no box on another, no arrow through a thing that isn't one of its ends, no words on a thing, no arrows along or across each other, no arrow with an end on nothing, and no second person in a diagram. Lines that run too close are faults too, as [room between lines](#room-between-lines) says.

- **The app puts it right first**, without a word: free room nearby, another way for the arrow, another place for its words, and for a plan a fresh layout of the agent's own parts, or the whole diagram in free space. What you drew or moved never moves by itself.
- **If it can't, the call is refused.** Nothing of that sentence is said or drawn, a plan is not taken, and the board is as it was. The answer names each fault with both things ("Storage" would lie on "Server") and says where there is room, in cells.
- **The only way through is a reason**, sent with the drawing or the plan: `on_purpose: [{ things: [a, b], why: "a sentence" }]`. It lets that one pair through and nothing else. It lapses when either thing is moved, resized or redrawn by the agent. An arrow with an end on nothing needs a reason of its own: the arrow, the thing at its other end and a sentence that says which end is free (the start or the end) and why, such as traffic from outside or the axis of a graph. An arrow with both ends free joins nothing, and nothing lets it through. The app itself never leaves an end loose: when it moves, redraws or drops a thing, the arrows on it follow or go with it. An arrow you drew may end anywhere.
- **Only what a call adds counts.** A fault that was already there, or that you caused by dragging, never gets a call refused, and a drawing that repairs part of a mess goes through.
- **Things that are meant to touch are never faults**: a box in its own area or group, a ring round things, a label on its own shape or arrow, an arrow touching its ends, a strike or a tick.
- **A move that is cut off goes on to its end**, not back, when going back would leave more faults than going on.

**One diagram, one person.** While a diagram of the agent's is on the board, `plan` with a new name is refused unless it has `new_diagram_because`, a sentence saying why. The refusal names the diagram to change. A second person in a diagram (a part shaped like a person, or a circle or box that is only "User", "Viewer", "Customer" and the like) is refused unless a reason names both. The refusal says to draw an arrow from the person who is there, in the plan's text. A new thing with no place goes next to the diagram on the board, not far off.

The log notes each refusal and each reason as kinds and counts, never words.

## Room between lines

Arrows keep clear of each other and of things, so that two lines never read as one thick line.

- Two arrows that run the same way for 40 px or more are at least 24 px apart, and 32 where there is room. A shorter stretch, as where two arrive at one side of a thing, may be closer.
- An arrow keeps 24 px from the side of a thing it doesn't join, and 16 px from the border of an area.
- An arrow goes round an area it has no part in, unless the way round is more than half as long again.
- The words of an arrow keep 8 px from any other arrow and any thing.
- A part with many arrows on one side grows, so that they stand apart. A part that is already on the board keeps its size.
- Where the room is not there, the diagram is given more room first. If it still can't be had, the arrow takes the closest way that breaks nothing the agent answers for.

The app checks this when it lays out a plan and when it tidies a move. For what the agent draws outside a plan it is an error, like a box on a box:

- **The app puts it right first**, without a word: another way for the arrow, free room nearby.
- **If it can't, the call is refused.** Nothing is said or drawn. The answer names both lines (an arrow by its two ends, as in "Search service → Fare service"), says how close they are and for how long, and gives one change that was tried and works: a cell to move one thing to with `at`, or leaving the arrow out. Two arrows between the same two things are told to become one arrow with both sets of words.
- **The only way through is a reason**, as for things that lie on each other: `on_purpose` with both names, the arrow again by its two ends.
- **Never refused**: a fault that was on the board before the call, what you caused by dragging, arrows that meet at one side for under 40 px, arrows that cross at a clear angle, and the arrows of a plan that was taken, when they are shown.
- **A plan's lines are the layout's job.** A plan is refused for its lines against the rest of the board, not against each other: the agent can't move a line inside a plan, so the layout is scored on them instead.
- `look` names such a fault once, as an fyi, like the others. It leaves out what a plan's own parts do to each other.

## Room between things

Things your agent draws outside a plan are spaced by the app too:

- Shapes stand at least 40 pixels apart.
- A diagram has at least one empty cell round it, whether the next thing is another diagram or a loose box.
- What adds to a diagram stays with it. A shape put beside one of its parts, or anything joined to a part by an arrow in the same sentence, may stand as close as 40 pixels, and counts as part of the diagram from then on.
- A thing asked for in a cell goes to that cell, however near a diagram it is.
- A thing asked for beside another goes to the nearest free place, and the answer says so if that is not quite where it was asked for. If that side is full, it goes on another side.
- If every side is full, the agent's own loose things move along to the right or down to make room, and the answer names them. Yours never move, and neither does anything in a diagram. Nothing you are pressing on moves either.

## The grid

The whole board has a grid. Columns are letters and rows are numbers, so `C2` is a place. A cell is 280 by 180: an ordinary box with room for an arrow and its words. `A1` is where the first thing of a board goes. Left of `A` come `-A`, `-B` and so on, and above row 1 come `0`, `-1` and so on.

- `draw` and `move` take `at`: a cell, where the thing sits in the middle, or a block such as `C2:E4`, which it fills. So `C2:D2` is a wide box and `C2:C4` a tall one. It is not used together with `right_of`, `below` and the rest.
- Nothing is drawn over what is there. If a cell is taken the nearest free one is used, and the answer says which. If a block is too small for the words the thing is made larger, and the answer says so.
- `look`, and the notes of `say`, give the cell of every thing, yours too. What you draw is never moved onto the grid. You are only told which cell it is in.
- What a flowchart, states or tables plan lays out sits on the grid: every part in the middle of a cell of its own, or of a block of them when it is larger, so no two share one. Arrows with many words get an empty cell between their ends.
- A plan's answer gives each part's cell, and `plan` takes `at` for its top left corner. In a flowchart, states or tables a part can be fixed with `A@{ at: "C2" }`, and the rest is laid out round it. A part moved or resized by cell stays so when the same diagram is planned again.
- An arrow takes `via`, up to four cells its line goes through.

The page shows no letters or numbers.

## Tidying without a word

You don't want to hear what your agent does to the board. `say` can come with `draw` and no `text`: the pen does it in silence, at its turn and at its usual speed, with no caption and nothing written down. Only what is already there can be changed this way: move, erase, ring, recolour and edits. New things are drawn while they are explained. If you cut in, what wasn't finished is taken back.

## Changing it

"Split that in two", "swap these", "put a cache in front", "delete everything about payments", "make this async": the agent changes what's there and doesn't start over. An arrow whose end is deleted goes too. Undo for you stays yours.

## Checking it

Most of this comes from [Bloodshot](https://github.com/anomalyco/bloodshot) (MIT), a film studio that agents drive with code. It never relies on the agent noticing a mistake in a picture. It checks with plain code first and looks second. We do it in the same order:

1. **Before the pen moves.** The app knows where everything will go, so it checks the plan first: things on top of each other, labels that don't fit, arrows through shapes, loose ends. It fixes what it can by itself, and what it can't it refuses, as [faults are errors](#faults-are-errors) says. You never see most mistakes, and it costs the agent no time.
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

## The plan language

Before it draws a diagram, your agent hands the app the whole thing with `plan`, as text. It is a part of [Mermaid](https://mermaid.js.org), which the agent already writes well, read by our own small reader. Nothing shows on the board until a sentence gets to it.

| Starts with | What it takes |
|---|---|
| `flowchart LR` (or `TB`, `RL`, `BT`) | `subgraph id [Title]` … `end`, nested; `A[Service]`, `A(Rounded)`, `A([Start or end])`, `A[(Database)]`, `A[[Queue]]`, `A{{Cache}}`, `A[/Storage/]`, `A((Circle))`, `A{Decision}`; `A@{ shape: person, label: "User" }` for person, phone, browser, service, database, queue, cache, storage, cloud, circle, decision, text; `-->`, `---`, `-.->` dashed, `<-->`, `--o`, words as `-->\|words\|` or `-- words -->`; `A & B --> C`; `:::blue`, `green`, `yellow`, `red`, `plain` |
| `sequenceDiagram` | `participant A as Name`, `actor`; `->>` `-->>` `->` `-->` `-x` `-)`; `+` and `-` or `activate` and `deactivate`; `Note over A,B:`, `left of`, `right of`; `alt`/`else`, `opt`, `loop`, `par`/`and`, `end` |
| `erDiagram` | `USER { uuid id PK }`; `A \|\|--o{ B : has`, and `..` for a dashed one |
| `stateDiagram-v2` | `[*]`, `A --> B: words`, `state "Long name" as A`, `state X { … }`, `<<choice>>` |
| `timeline` | `title`, `section`, `2016 : event : event` |
| `quadrantChart` | `x-axis Low --> High`, `y-axis`, `quadrant-1` to `quadrant-4`, `Name: [0.3, 0.7]` |
| `grid` (ours) | `columns: A \| B`, then a row a line, `heading: one \| two` |
| `screen phone` or `screen browser` (ours) | a line each: `bar`, `heading`, `text`, `image`, `field`, `button`, `buttons a \| b`, `list a \| b`, `stories a \| b`, `tabs a \| b` |

In a flowchart, `<br/>` in a label starts a second line for the detail of a thing, which is still called by its first line. A plain box whose name says what it is, such as `Feed cache`, `Upload queue`, `Postgres` or `CDN`, gets that shape and colour without being told.

Every one takes `title` and `%%` comments. A line the app can't read is skipped and told with its number, and the rest still works. Styles (`classDef`, `style`, `click`) are not used.

A plan holds at most 20,000 characters, 600 lines, 120 parts and 240 connections, and labels are cut at 60 characters. A call holds 12 diagrams.

## Tools and answers

- `plan { name, text, title?, below? | right_of? }` draws nothing. It answers `{ planned, show_in_this_order, problems?, new?, changed?, moved?, gone? }`. Each entry is a name. Sending the same `name` again changes that diagram.
- `say`'s `draw` takes `{ kind: "show", target, diagram? }`, where `target` is a part's name, such as `Feed service`, `API -> Queue` or `step 3`. It also takes `{ kind: "move", target }` without a place, for what the plan now has somewhere else, and `{ kind: "erase", target }`.
- A sentence shows at most three things. What has to come first is shown first and counts. The diagram's title and frame come along and don't count.
- `look { at: DIAGRAM }` lists one diagram, and its note names what is not shown yet and what is planned differently from how it is drawn. `look { text: true }` also gives the diagram in the plan language, with what you changed.

Parts are placed by the app: a layered layout for flowcharts, states and tables, a column for each participant in a sequence, and fixed forms for the rest.

A new flowchart, state diagram or set of tables is laid out twice: by [ELK](https://github.com/kieler/elkjs), a layout program, and by the app itself. The app takes the one that breaks no rule below and has fewer crossed arrows, as long as it isn't shown much smaller. ELK runs in the JavaScript runner that comes with macOS, for a fraction of a second, and is given sizes and links, never words. If it can't run, or takes over 2 seconds, the app's own layout is used. The voice doesn't wait for it.

This is how the app does it. A flowchart with areas is laid out the way you'd draw it. The areas come first, in the direction the diagram reads and close together; two areas that send as much to each other stand one above the other. Then the parts inside each area, in the order that crosses the fewest arrows. Arrows are level and upright lines that leave and enter by the sides facing each other. For a queue the arrow follows the work, from producer to queue to consumer; an arrow that says a consumer takes from the queue but points at it is called out, and the consumer is still put after the queue.

A large one is made to fit a screen. A few ways of setting it out are tried (in two rows, with an area's parts in two rows, or with the arrows' words in shorter lines), and the one that shows largest with the fewest crossed arrows is kept. An area is drawn round its first part, when that appears, and its edge is drawn again as more appear, so there is never an empty box. The words on arrows are kept off the edges and names of areas, off other lines and off the number of a stack.

A long flowchart or state diagram with no areas would run off the screen. When its words would be shown smaller than 12 pixels, it's folded into rows that each read the same way, like lines of text. One that reads down is folded into columns side by side. The arrow from the end of one row to the start of the next goes through the free space between them. A plan that fits is left as one row. Adding a part to a folded diagram doesn't move the others. Adding one to a diagram that only just fitted may fold it, and then everything moves at once. A diagram with a part fixed by `at`, or one you moved, is not folded. A very long one with many words or branches can still be too small to read all at once.

### What a graph keeps to

Every flowchart, state diagram and tables plan is checked before anything is drawn:

- No two arrows lie on each other, or run side by side closer than 14 pixels for more than 20. Arrows are never merged.
- No arrow goes through a shape, the number of a stack, the name of an area or the words of another arrow.
- No words lie on a shape, a line or other words.
- Nothing is squeezed. Shapes stand at least 40 pixels apart, an arrow passes at least 14 from a shape it doesn't join, words have 2 pixels round them, and every arrow shows at least 14 pixels of line before its words and 22 after them, where the head is.
- Where two arrows have to cross, they cross at more than 30 degrees, not at a corner and not under words.
- No two arrows touch. Neither an end nor a corner of one comes within 8 pixels of another.
- No arrow runs closer than 14 pixels beside the edge of an area for more than 20. It may cross it.
- The last stretch into a shape is at least 24 pixels, so that the head has room. So is the first one where the start has a mark too, as between tables.
- An arrow from a shape back to itself has its two ends at least 24 apart and its long sides too, and stays outside the shape.
- An arrow goes into a shape, and leaves one, within 45 degrees of straight on. A round shape, a diamond or a person is taken as the oval that fills its room.

Last, arrows are tidied: where the two ends face each other an arrow is drawn straight, and little steps are taken out, as long as nothing above gets worse.

In a flowchart, lines and words also keep off where a stack and its number would be, since a count can be given later. Shapes are not moved further apart for it, so a stack given later takes 16 of the 40 pixels between two of them.

A plan whose layout breaks one of these is mended. First a little more room is tried, then only the arrows at fault are laid again on tracks of their own, level and upright, and if that is not enough every arrow is, with the parts moved apart until it fits. It takes more room rather than squeeze. When a plan changes a diagram that is on the board, what is there stays where it is, and the answer says what could not be kept.

Changing a plan keeps placed things where they are and puts new ones in the nearest free room. An arrow between two things that stay is left as it is where that works. Otherwise arrows may move: one the plan now sends another way goes there on the board as soon as the plan is read, and the arrows are laid on tracks of their own if that is what keeps the parts where they are. If a change adds more than a third new parts, or tangles the arrows, the diagram is laid out afresh and the pen moves everything at once, without a word. What you moved stays where you put it.

## Messages

These add to [the second build's](slice-2.md#messages). A mark can now also have:

| Field | What it is |
|---|---|
| `form` | a shape the page builds from plain ones: `database`, `queue`, `cache`, `storage`, `cloud`, `person`, `phone`, `browser`, `pill`, `start`, `end`, `cell` (sharp corners) |
| `rows` | lines under the title, as a table's columns |
| `dashed` | a broken line |
| `tail`, `head` | how an arrow starts and ends: `none`, `arrow`, `dot`, `bar`, `one`, `one_or_many`, `many` |
| `font` | the size of the words |
| `with` | marks drawn and moved with this one, named `shape~1`, `shape~2` |

Everything a mark is made of is one group on the board, so you can drag it as one, and each piece of it is an ordinary shape you can change.
