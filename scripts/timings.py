#!/usr/bin/env python3
"""timings.py LOG...: the three timings of docs/slice-1.md, from the app's log (its stderr).

First answer: from the person's last sound to the agent's first sound, as the page played it.
Duck: from the person's first sound over the agent to the app sending `duck`.
Stop: from that first sound to the page saying it has stopped.
"""
import re, statistics, sys

STEP = re.compile(r'step="?(\w+)"? t=(\d+)(?: sentence=(\d+))?')


def read(paths):
    for path in paths:
        with open(path, errors="replace") as log:
            for line in log:
                found = STEP.search(line)
                if found:
                    name, at, sentence = found.groups()
                    yield name, int(at), int(sentence) if sentence else None


def measure(steps):
    """Returns the three lists of times in milliseconds."""
    answer, duck, stop = [], [], []
    talked = stopped_talking = None
    ducked_for = None
    for name, at, sentence in steps:
        if name == "call_opened":
            talked = stopped_talking = ducked_for = None
        elif name == "talking":
            talked = at
        elif name == "person_stopped":
            stopped_talking = at
        elif name == "first_sound_played" and stopped_talking is not None:
            # Only the first sentence after the person stopped is the answer to them.
            answer.append(at - stopped_talking)
            stopped_talking = None
        elif name == "duck_sent" and talked is not None:
            duck.append(at - talked)
            ducked_for = talked
        elif name == "stopped" and ducked_for is not None:
            stop.append(at - ducked_for)
            ducked_for = None
    return answer, duck, stop


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    names = ("first answer (target 2000 ms)", "duck (target 300 ms)", "stop (target 600 ms)")
    for name, times in zip(names, measure(read(sys.argv[1:]))):
        if times:
            print(f"{name}: median {statistics.median(times):.0f} ms, worst {max(times)} ms, "
                  f"{len(times)} times: {' '.join(map(str, times))}")
        else:
            print(f"{name}: not seen")


if __name__ == "__main__":
    main()
