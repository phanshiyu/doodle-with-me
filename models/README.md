# Models

`turns/Turns.tla` models whose turn it is on a call and what the agent has been told. TLC checks it against the rules at the end of the file, such as "what the person said reaches the agent exactly once".

You need Java and `tla2tools.jar`:

```sh
cd models/turns && java -cp tla2tools.jar tlc2.TLC -workers auto Turns.tla
python3 models/mutate.py java tla2tools.jar
```

`Turns.cfg` allows two sentences and two remarks. `Full.cfg` allows three of each and took 50 minutes on a busy Mac mini (2,229,864 states, no violations, 27 December 2026). Run it with `-config Full.cfg` after changing the rules.

The second command breaks one guard at a time and fails if TLC doesn't object. The model leaves out real time, the words themselves and anything the pen does.
