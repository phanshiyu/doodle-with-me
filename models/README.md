# Checking the turn-taking

Interruptions are easy to get wrong, so we wrote the rules down in `turns/Turns.tla` and let a program called TLC try every order things can happen in. It checks that:

- your agent hears everything you say, once
- a stopped sentence never comes back
- "mm-hm" never stops your agent
- your agent never starts talking over you
- if you say "yeah" just as it finishes, that counts as an answer
- nothing gets stuck on quiet

To run it you need Java and `tla2tools.jar`:

```sh
cd models/turns && java -cp tla2tools.jar tlc2.TLC -workers auto Turns.tla
python3 models/mutate.py java tla2tools.jar
```

The first takes about a minute. The second breaks the rules on purpose, one at a time, and complains if TLC doesn't notice.

If you change the rules, also run the first one with `-config Full.cfg`. It tries longer conversations and took 50 minutes on a busy Mac mini: 2,229,864 situations, no problems (27 December 2026).

It doesn't check timing, what the words mean or how the drawing looks.
