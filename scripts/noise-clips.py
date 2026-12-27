#!/usr/bin/env python3
"""Makes the clips the noise measurement is run on. Speech comes from macOS `say`, noise from the
code below. Nothing is downloaded, and nothing made here belongs in the repository.

    scripts/noise-clips.py DIR

DIR gets 16 kHz mono 16 bit WAVs and `clips.tsv`, one line per clip:
name, category, half (practice or judge), the right answer (the words that are said, or
`nothing`), where the speech starts in ms (or -1). Every other clip of a kind goes to the half
that settings may be tuned on; nothing is ever tuned on the other.

The category is free text and the counts are made per category, so a new case (a second person,
the agent's own voice) is one more loop at the end of `main` that calls `keep`. Leave the answer `nothing`
for sound that should never reach the agent. Add new clips at the end, so that the
numbers of the old ones stay.
"""
import array, math, os, random, subprocess, sys, tempfile, wave

RATE = 16_000
VOICES = ["Samantha", "Daniel", "Karen", "Moira", "Rishi", "Tara"]
# What is said.
PHRASES = [
    "Yes.", "No.", "The left one.", "Postgres.", "Stop.", "Wait.", "Okay.", "The second one.",
    "Redis.", "Not that one.", "Make it a queue.", "Sure.",
    "No, put a cache in front of the database.", "Hold on.",
]
KEYS = dict(zip(PHRASES, [
    "yes", "no", "left", "postgres", "stop", "wait", "ok", "second", "redis", "not", "queue", "sure",
    "cache", "hold",
]))
BABBLE = [
    "I was telling her that the train was late again this morning and nobody said a word about it.",
    "So we had dinner at the little place near the corner and then walked home in the rain.",
    "The meeting is moved to three because the room is taken and he forgot to book another.",
    "Did you see the match last night, the second half was completely different from the first.",
    "My brother wants to paint the kitchen green which I think is a terrible idea honestly.",
    "Please remind me to water the plants before we leave on Friday afternoon.",
]
NOISES = ["fan", "keyboard", "street", "music", "babble"]
LEVELS = {"quiet": -45, "medium": -35, "loud": -25}  # dBFS
SPEECH_DB = -23


def rms(samples):
    return math.sqrt(sum(s * s for s in samples) / max(1, len(samples)))


def at_level(samples, db):
    gain = 32768 * 10 ** (db / 20) / max(1e-9, rms(samples))
    return [s * gain for s in samples]


def lowpass(samples, hz):
    a = math.exp(-2 * math.pi * hz / RATE)
    out, y = [], 0.0
    for s in samples:
        y = a * y + (1 - a) * s
        out.append(y)
    return out


def white(rng, n):
    return [rng.uniform(-1, 1) for _ in range(n)]


def fan(rng, n):
    air = lowpass(white(rng, n), 700)
    hum = rng.uniform(90, 130)
    return [a + 0.05 * math.sin(2 * math.pi * hum * i / RATE) + 0.03 * math.sin(4 * math.pi * hum * i / RATE)
            for i, a in enumerate(air)]


def keyboard(rng, n):
    out = [rng.uniform(-0.002, 0.002) for _ in range(n)]
    at = 0
    while True:
        at += int(RATE * rng.choice([0.08, 0.11, 0.14, 0.2, 0.45]) * rng.uniform(0.8, 1.2))
        if at + 800 >= n:
            return out
        loud = rng.uniform(0.4, 1.0)
        for i in range(800):
            out[at + i] += loud * rng.uniform(-1, 1) * math.exp(-i / rng.uniform(60, 140))


def street(rng, n):
    rumble = lowpass(lowpass(white(rng, n), 250), 250)
    hiss = lowpass(white(rng, n), 3000)
    phase = rng.uniform(0, 6)
    out = []
    for i, (r, h) in enumerate(zip(rumble, hiss)):
        passing = 0.6 + 0.4 * math.sin(phase + 2 * math.pi * 0.23 * i / RATE)
        out.append(passing * (r * 4 + h * 0.25))
    return out


def music(rng, n):
    out = [0.0] * n
    roots = [220.0, 261.6, 293.7, 329.6]
    beat = int(RATE * 0.5)
    for start in range(0, n, beat):
        root = rng.choice(roots)
        notes = [root, root * 1.26, root * 1.5, root * 2 * rng.choice([1, 1.122, 1.335])]
        for i in range(min(beat, n - start)):
            t = i / RATE
            tone = sum(math.sin(2 * math.pi * f * t) + 0.3 * math.sin(4 * math.pi * f * t) for f in notes)
            kick = math.sin(2 * math.pi * 60 * t) * math.exp(-t * 30) * 6
            out[start + i] = tone * (0.4 + 0.6 * math.exp(-t * 4)) + kick
    return out


def said(folder, voice, text):
    path = os.path.join(folder, "say.aiff")
    wav = os.path.join(folder, "say.wav")
    for _ in range(5):  # `say` now and then writes a silent file
        for old in (path, wav):
            if os.path.exists(old):
                os.remove(old)
        subprocess.run(["say", "-v", voice, "-o", path, text], check=True)
        subprocess.run(["afconvert", "-f", "WAVE", "-d", f"LEI16@{RATE}", "-c", "1", path, wav], check=True)
        with wave.open(wav) as f:
            samples = array.array("h", f.readframes(f.getnframes()))
        loud = [i for i, s in enumerate(samples) if abs(s) > 330]
        if loud:
            return [float(s) for s in samples[loud[0]:loud[-1] + 1]]
    sys.exit(f"`say -v {voice}` stays silent for {text!r}")


def babble(folder, rng, n, cache):
    out = [0.0] * n
    for voice, text in zip(VOICES, BABBLE):
        if voice not in cache:
            cache[voice] = lowpass(said(folder, voice, text), 2200)  # across the room
        talk = cache[voice]
        start = rng.randrange(len(talk))
        for i in range(n):
            out[i] += talk[(start + i) % len(talk)]
    return out


def noise(kind, folder, rng, seconds, db, cache):
    n = int(RATE * seconds)
    made = babble(folder, rng, n, cache) if kind == "babble" else globals()[kind](rng, n)
    return at_level(made, db)


def hum(rng, n):
    """Somebody humming or murmuring without words: a voice to the ear, nothing to the recogniser."""
    out = [0.0] * n
    at = RATE // 2
    while at + RATE < n:
        length = int(RATE * rng.uniform(0.3, 0.8))
        pitch, phase, source = rng.uniform(110, 220), 0.0, []
        for i in range(length):
            phase += pitch * (1 + 0.05 * math.sin(2 * math.pi * 3 * i / RATE)) / RATE
            source.append((phase % 1 * 2 - 1) * math.sin(math.pi * i / length))
        source = resonance(source, 300, 100)
        peak = max(map(abs, source))
        for i, s in enumerate(source):
            out[at + i] += s / peak
        at += length + int(RATE * rng.uniform(0.4, 1.2))
    return out


def resonance(samples, hz, width):
    r = math.exp(-math.pi * width / RATE)
    a1, a2 = 2 * r * math.cos(2 * math.pi * hz / RATE), -r * r
    y1 = y2 = 0.0
    out = []
    for s in samples:
        y1, y2 = s + a1 * y1 + a2 * y2, y1
        out.append(y1)
    return out


def mixed(parts, seconds):
    """`parts` are (start in seconds, samples)."""
    out = [0.0] * int(RATE * seconds)
    for start, samples in parts:
        offset = int(RATE * start)
        for i, s in enumerate(samples[:max(0, len(out) - offset)]):
            out[offset + i] += s
    return array.array("h", [max(-32768, min(32767, int(s))) for s in out])


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    folder = sys.argv[1]
    os.makedirs(folder, exist_ok=True)
    lines, counts, cache = [], {}, {}

    def keep(category, key, answer, onset_ms, samples):
        number = counts.get(key, 0)
        counts[key] = number + 1
        name = f"{len(lines):04d}-{category}"
        with wave.open(os.path.join(folder, name + ".wav"), "wb") as f:
            f.setnchannels(1)
            f.setsampwidth(2)
            f.setframerate(RATE)
            f.writeframes(samples.tobytes())
        half = "practice" if number % 2 == 0 else "judge"
        lines.append("\t".join([name, category, half, answer, str(onset_ms)]))

    with tempfile.TemporaryDirectory() as work:
        # Noise with nobody speaking: two short and two long clips of each kind and level.
        for kind in NOISES:
            for level, db in LEVELS.items():
                for take in range(4):
                    rng = random.Random(f"{kind}{level}{take}")
                    seconds = 3.0 if take < 2 else 8.0
                    sound = noise(kind, work, rng, seconds, db, cache)
                    keep("noise", (kind, level), "nothing", -1, mixed([(0.5, sound)], seconds + 2.5))
        # Short answers in a quiet room.
        for text in PHRASES:
            for voice in VOICES:
                speech = at_level(said(work, voice, text), SPEECH_DB)
                end = 0.8 + len(speech) / RATE
                keep("clean", ("clean", text), text, 800, mixed([(0.8, speech)], end + 2.5))
        # The same over noise that starts first and goes on for a while afterwards.
        take = 0
        for kind in NOISES:
            for level, db in LEVELS.items():
                for text in PHRASES:
                    voice = VOICES[take % len(VOICES)]
                    take += 1
                    rng = random.Random(f"{kind}{level}{KEYS[text]}")
                    speech = at_level(said(work, voice, text), SPEECH_DB)
                    start = 1.8
                    end = start + len(speech) / RATE
                    sound = noise(kind, work, rng, end + 2.0 - 0.3, db, cache)
                    keep("over", (kind, level), text, int(start * 1000),
                         mixed([(0.3, sound), (start, speech)], end + 4.0))
        # Humming with nobody speaking: a voice without words.
        for level, db in LEVELS.items():
            for take in range(4):
                rng = random.Random(f"hum{level}{take}")
                sound = at_level(hum(rng, RATE * 8), db)
                keep("hum", ("hum", level), "nothing", -1, mixed([(0.5, sound)], 10.5))
    with open(os.path.join(folder, "clips.tsv"), "w") as f:
        f.write("\n".join(lines) + "\n")
    print(f"{len(lines)} clips in {folder}")


if __name__ == "__main__":
    main()
