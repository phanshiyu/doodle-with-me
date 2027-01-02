# Whose turn it is

The call bar has one line that says whose turn it is. It is always there, in the same place, and it is always exactly one of these:

| What it says | When |
|---|---|
| Getting ready… | From Join until the microphone is sending sound, speech is loaded and your agent has made its first call. After 3 seconds it says which of the three it is waiting for. |
| Go ahead, I'm listening | Your agent has a `listen` open and nothing is queued. The first time in a call a soft two-note sound goes with it. |
| Hearing you | Speech says you are talking, and words keep coming: after 4 seconds without a new one it is taken for noise. The loudness of the page's own microphone has nothing to do with it. |
| Claude is thinking, reading files, searching, running a command, drawing | Your agent is busy and nothing is sounding. It starts when your words are handed over. From 5 seconds it counts the seconds, and from 15 it adds "You can still talk". |
| Claude is talking | Its voice is playing. The first two times it adds "talk any time to cut in". |
| I can't hear any words | Speech has stopped working, or your microphone is sending sound that is loud enough to be talking and speech hears no words in it (see below). |
| You're muted | You pressed Mute. |

The app decides which one and sends it. The page only shows it, apart from three things only the page can know: the line is lost, the microphone is gone, or the call is over.

"Go ahead" never shows while your agent isn't listening. If it isn't listening and nothing runs, the bar says it is thinking. A gap between two sentences of one answer stays "thinking".

A status stays for at least 400 milliseconds, so the bar doesn't flicker. "Hearing you" comes and goes at once.

Screen readers are told each change politely. The counting seconds are not read out. With reduced motion the marks stand still.

## When it can't hear you

Speech takes a while to load. You may start talking before it is ready, and nothing used to say so. Now:

- The bar says "Getting ready" until speech is ready.
- It also says "I can't hear you yet", because what you say before then is lost. Keeping it is on the list.
- If your microphone sends 3 seconds of loud sound and speech hears no words in it, the bar says "I can't hear any words" and your agent is told once. A waiting `listen` ends so it hears about it at once. Single noises don't add up: a pause of 3 seconds starts the count again.
- Once speech has heard you in a call, it works, so loud sound without words is most likely noise. Then it takes 10 seconds, and your agent isn't told.
- The bar stops saying it when it hears you, or 10 seconds after the noise stops.
- Your agent isn't told while you are muted or while it is talking itself, so its own voice coming back into your microphone doesn't count.

## The log

The server that starts when you log in used to throw its messages away. Now the server and each app it starts write to `~/Library/Logs/doodle-with-me/doodle-with-me.log`. It holds steps, versions, the models speech picked, errors, and the loudness of your microphone as numbers every 10 seconds. It never holds a word you said or anything drawn, and never sound.

The file is readable by you only. It stops at 1 MB and the next line starts a new one; the one before it stays as `doodle-with-me.log.1`, and the one before that goes.

`doodle-with-me check` names the log and prints its last five warnings and errors.

## Why it is there

On 1 January 2027 a first call had long pauses, and it wasn't clear what the agent was doing or when to speak. The old line under the captions appeared once, 2 seconds after a remark, and never counted.

## How it is checked

`app/src/app/session/status.rs` is one function from what the call knows to the status. Its tests try every state. The replays (`scripts/eval calls replay`) score every scripted call on three things:

- `go_ahead_early`: "go ahead" shown before speech and the agent were ready.
- `status_gap_s`: the longest stretch after Join with no status, or still "getting ready" when everything was ready. The limit is 2 seconds.
- `status_flicker`: statuses that lasted under 350 milliseconds, not counting "hearing you".

`speech-loads-slowly` plays a call where speech takes 6 seconds to load. `nothing-heard-is-said` gives the page a steady tone that speech finds no words in, and checks that the bar says so within 6 seconds of Join (`silence_said_s`) and that the agent is told exactly once (`silence_told`).
