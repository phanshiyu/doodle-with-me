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
- nothing gets stuck on quiet

To run it you need Java and `tla2tools.jar`:

```sh
cd models/turns && java -cp tla2tools.jar tlc2.TLC -workers auto Turns.tla
python3 models/mutate.py java tla2tools.jar
```

The first takes about five minutes. The second breaks the rules on purpose, one at a time, and complains if TLC doesn't notice.

If you change the rules, also run the first one with `-config Full.cfg`. It tries longer conversations and took 50 minutes on a busy Mac mini: 2,229,864 situations, no problems (27 December 2026). That was before the rules about noise, which have only had the first, shorter check: 390,640 situations, no problems.

It doesn't check timing, what the words mean or how the drawing looks.
