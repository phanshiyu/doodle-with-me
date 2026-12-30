#!/usr/bin/env python3
"""Plays the clips of noise-clips.py to a real doodle-speech, in real time, and writes down
everything it says with how much sound it had been sent by then.

    scripts/noise-run.py --models DIR[:DIR] --binary PATH [options] CLIPS EVENTS

EVENTS holds one `clip` line per clip followed by its events, tab separated. Times are in ms from
the start of the clip. `app/src/app/turns/replay.rs` reads it.
"""
import argparse, array, importlib.machinery, importlib.util, os, sys, tempfile, time, wave

RATE = 16_000
CHUNK = 320  # 20 ms
PAUSE_MS = 1_000


def check_module():
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "speech-check")
    loader = importlib.machinery.SourceFileLoader("speech_check", path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader("speech_check", loader))
    loader.exec_module(module)
    return module


def line(event, sent_ms, base):
    kind = event["type"]
    if kind in ("talking", "quiet"):
        return f"{kind}\t{sent_ms}\t{max(0, event['at_ms'] - base)}"
    if kind == "heard":
        return "\t".join(["heard", str(sent_ms), str(max(0, event["from_ms"] - base)),
                          str(max(0, event["until_ms"] - base)), "1" if event["sure"] else "0",
                          "1" if event["settled"] else "0", " ".join(event["text"].split())])
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("--models", required=True, help="the model folders, with : between them")
    parser.add_argument("--binary", required=True)
    parser.add_argument("--shard", default="0/1")
    parser.add_argument("--from", dest="first", type=int, default=0, help="the first clip to play; adds to EVENTS")
    parser.add_argument("--count", type=int, default=None, help="how many clips to play from there")
    parser.add_argument("--only", help="only these categories, comma separated")
    parser.add_argument("--fresh", action="store_true",
                        help="a new speech process for every clip, so that noise starts in a quiet room")
    parser.add_argument("clips")
    parser.add_argument("events")
    args = parser.parse_args()
    shard, shards = map(int, args.shard.split("/"))
    with open(os.path.join(args.clips, "clips.tsv")) as f:
        clips = [l.split("\t") for l in f.read().splitlines()][args.first:][:args.count][shard::shards]
    module = check_module()
    if args.only:
        clips = [clip for clip in clips if clip[1] in args.only.split(",")]
    with open(args.events, "a" if args.first else "w") as out:
        for group in ([[clip] for clip in clips] if args.fresh else [clips]):
            play(module, args, group, out)


def play(module, args, clips, out):
    """The clips, one after another, to one speech process."""
    with tempfile.TemporaryDirectory(prefix="dnr-") as folder:
        speech = module.Speech(args.binary, args.models.split(os.pathsep), folder, [])
        # Noise can leave speech with nothing to say for longer than speech-check waits.
        speech.socket.settimeout(None)
        try:
            speech.wait(module.of("ready"))
            sent = 0  # samples
            for name, category, half, answer, onset in clips:
                with wave.open(os.path.join(args.clips, name + ".wav")) as f:
                    sound = array.array("h", f.readframes(f.getnframes()))
                sound.extend([0] * (RATE * PAUSE_MS // 1000))
                sound.extend([0] * (-len(sound) % CHUNK))
                base = sent * 1000 // RATE
                mark = len(speech.events)
                stamps = []  # (seconds, samples of this clip sent by then)
                start = time.monotonic()
                for offset in range(0, len(sound), CHUNK):
                    time.sleep(max(0, start + (offset + CHUNK) / RATE - time.monotonic()))
                    speech.send(1, sound[offset:offset + CHUNK].tobytes())
                    stamps.append((time.monotonic(), offset + CHUNK))
                sent += len(sound)
                speech.ask(type="taken", until_ms=sent * 1000 // RATE)
                kind = category + "-quiet-room" if args.fresh else category
                out.write(f"clip\t{name}\t{kind}\t{half}\t{answer}\t{onset}\t{len(sound) * 1000 // RATE}\n")
                upto = 0
                for at, event in list(speech.events[mark:]):
                    while upto + 1 < len(stamps) and stamps[upto + 1][0] <= at:
                        upto += 1
                    found = line(event, stamps[upto][1] * 1000 // RATE, base)
                    if found:
                        out.write(found + "\n")
                out.flush()
        except OSError:
            speech.child.wait(10)
            sys.exit(f"doodle-speech went away with {speech.child.returncode}:\n{speech.tail()}")
        finally:
            speech.socket.close()
            speech.child.wait(10)
            print(f"peak_mb {speech.peak_kb // 1024}")

if __name__ == "__main__":
    main()
