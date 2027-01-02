# Whose turn it is

The call bar has one line that says whose turn it is. It is always there, in the same place, and it is always exactly one of these:

| What it says | When |
|---|---|
| Getting ready… | From Join until the microphone is sending sound, speech is loaded and your agent has made its first call. After 3 seconds it says which of the three it is waiting for. |
| Go ahead, I'm listening | Your agent has a `listen` open and nothing is queued. The first time in a call a soft two-note sound goes with it. |
| Hearing you | Speech says you are talking. The loudness of the page's own microphone has nothing to do with it. |
| Claude is thinking, reading files, searching, running a command, working on the drawing | Your agent is busy and nothing is sounding. It starts when your words are handed over. From 5 seconds it counts the seconds, and from 15 it adds "You can still talk". |
| Claude is talking | Its voice is playing. The first two times it adds "talk any time to cut in". |
| I can't hear any words | Speech has stopped working. |
| You're muted | You pressed Mute. |

The app decides which one and sends it. The page only shows it, apart from three things only the page can know: the line is lost, the microphone is gone, or the call is over.

"Go ahead" never shows while your agent isn't listening. If it isn't listening and nothing runs, the bar says it is thinking. A gap between two sentences of one answer stays "thinking".

A status stays for at least 400 milliseconds, so the bar doesn't flicker. "Hearing you" comes and goes at once.

Screen readers are told each change politely. The counting seconds are not read out. With reduced motion the marks stand still.

## Why it is there

On 1 January 2027 a first call had long pauses, and it wasn't clear what the agent was doing or when to speak. The old line under the captions appeared once, 2 seconds after a remark, and never counted.

## How it is checked

`app/src/app/session/status.rs` is one function from what the call knows to the status. Its tests try every state. The replays (`scripts/eval calls replay`) score every scripted call on three things:

- `go_ahead_early`: "go ahead" shown before speech and the agent were ready.
- `status_gap_s`: the longest stretch after Join with no status, or still "getting ready" when everything was ready. The limit is 2 seconds.
- `status_flicker`: statuses that lasted under 350 milliseconds, not counting "hearing you".

`speech-loads-slowly` plays a call where speech takes 6 seconds to load.
