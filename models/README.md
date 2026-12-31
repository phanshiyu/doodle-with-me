# Checking the turn-taking

Interruptions are easy to get wrong, so we wrote the rules down in `turns/Turns.tla` and let a program called TLC try every order things can happen in. It checks that:

- your agent hears everything you say, once
- the sound of a remark is kept until it's finished, so a later reading has all of it, and forgotten after, so nothing is read twice
- a sentence your agent was told is queued is played to the end, or thrown away by real words and then named to it
- a tool call is held to ask your agent to speak first at most once for what you said, and never instead of your words
- a short sound nobody could make out is never mentioned ahead of words your agent has not had
- your agent is never left waiting in `listen` for words it was already given along with another call
- a `say` written before your agent could read the words that just went out (it reaches the app less than 800 ms after them) answers nothing: the words stay owed
- a few words speech wasn't sure of, that don't object, don't keep your agent's next sentence back: it is queued and the words wait for the next `listen`; sure words and words that object always come first
- a stopped sentence never comes back
- "mm-hm" never stops your agent, and neither does sound with no words in it
- words speech isn't sure of don't stop it until two readings in a row agree
- noise that goes on gives the agent its voice back
- your agent is only told about remarks that have words
- your agent never starts talking over you
- if you say "yeah" just as it finishes, that counts as an answer
- a "yes" while it is still asking its last question counts too, and it hears it once the question is over
- nothing gets stuck on quiet
- talking stops the voice, not the drawing: what a stopped sentence was to draw is held until the remark is over, then finished without a word, unless the remark objects
- the drawing of a `say` that was cut in is held and kept or dropped under the same rule
- after an objection nothing is drawn until your agent asks again, and what was kept but not yet drawn is taken back
- every drawing ends once, drawn or named to your agent as not drawn, and a kept drawing finishes however long you go on talking

To run it you need Java and `tla2tools.jar`. The check is in two parts, because checking that things happen in the end takes far more memory than checking that nothing bad happens.

```sh
cd models/turns
java -cp tla2tools.jar tlc2.TLC -workers auto -config Turns.cfg Turns.tla
java -cp tla2tools.jar tlc2.TLC -workers auto -config Live.cfg -lncheck final Turns.tla
java -cp tla2tools.jar tlc2.TLC -workers auto -config Ink.cfg -lncheck final Turns.tla
cd ../.. && python3 models/mutate.py java tla2tools.jar
```

The last one breaks the rules on purpose, one at a time (35 of them, all noticed on 31 December 2026), and complains if TLC doesn't notice.

| Config | What it checks | Sentences, remarks, messages on the way, ticks to noise, hooks that die, `say`s cut in with a drawing | Situations |
| --- | --- | --- | --- |
| `Turns.cfg` | that nothing bad happens | 2, 2, 5, 3, 1, 1 | 30,000,460, no problems in 4 minutes 7 seconds (31 December 2026) |
| `Live.cfg` | that everything that should happen does | 1, 2, 4, 2, 1, 0 | 609,282, no problems in 22 minutes 43 seconds (31 December 2026), before the last change to the rules. After it there are 1,169,482, and that check was stopped after 75 minutes, unfinished |
| `Ink.cfg` | that every drawing ends, drawn or named as not drawn | 1, 2, 2, 1, 0, 1 | 235,631, no problems in 3 minutes 41 seconds (31 December 2026) |

So what should happen in the end is checked on smaller sizes only. At the size of `Turns.cfg` the old check of the end took more than 50 minutes on 30 December and was stopped.

`Full.cfg` tries longer conversations. It hasn't been run since a yes over a question was added. Its last run took 50 minutes on a busy Mac mini: 2,229,864 situations, no problems (27 December 2026), before the rules about noise and drawings.

The drawing of a stroke the app makes by itself, to finish a move the person cut off, has no voice and is not in the model.

It doesn't check timing, what the words mean or how the drawing looks.
