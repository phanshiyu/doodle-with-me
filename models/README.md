# Checking the turn-taking

Interruptions are easy to get wrong, so we wrote the rules down in `turns/Turns.tla` and let a program called TLC try every order things can happen in. It checks that:

- your agent hears everything you say, once
- the sound of a remark is kept until it's finished, so a later reading has all of it, and forgotten after, so nothing is read twice
- a sentence your agent was told is queued is played to the end, or thrown away by real words and then named to it
- a tool call is held to ask your agent to speak first at most once for what you said, and never instead of your words
- a short sound nobody could make out is never mentioned ahead of words your agent has not had
- your agent is never left waiting in `listen` for words it was already given along with another call
- a stopped sentence never comes back
- "mm-hm" never stops your agent, and neither does sound with no words in it
- words speech isn't sure of don't stop it until two readings in a row agree
- noise that goes on gives the agent its voice back
- your agent is only told about remarks that have words
- your agent never starts talking over you
- if you say "yeah" just as it finishes, that counts as an answer
- a "yes" while it is still asking its last question counts too, and it hears it once the question is over
- nothing gets stuck on quiet

To run it you need Java and `tla2tools.jar`. The check is in two parts, because checking that things happen in the end takes far more memory than checking that nothing bad happens.

```sh
cd models/turns
java -cp tla2tools.jar tlc2.TLC -workers auto -config Turns.cfg Turns.tla
java -cp tla2tools.jar tlc2.TLC -workers auto -config Live.cfg -lncheck final Turns.tla
cd ../.. && python3 models/mutate.py java tla2tools.jar
```

The last one breaks the rules on purpose, one at a time, and complains if TLC doesn't notice.

| Config | What it checks | Sentences, remarks, messages on the way, ticks to noise, hooks that die | Situations |
| --- | --- | --- | --- |
| `Turns.cfg` | that nothing bad happens | 2, 2, 5, 3, 1 | 1,121,014, no problems in 7 minutes (30 December 2026) |
| `Live.cfg` | that everything that should happen does | 1, 2, 4, 2, 1 | 143,795, no problems in 7 minutes (30 December 2026) |

So what should happen in the end is checked on the smaller size only, with one sentence. At the size of `Turns.cfg` TLC was still checking it after 50 minutes and we stopped it.

`Full.cfg` tries longer conversations. It hasn't been run since a yes over a question was added. Its last run took 50 minutes on a busy Mac mini: 2,229,864 situations, no problems (27 December 2026), before the rules about noise.

It doesn't check timing, what the words mean or how the drawing looks.
