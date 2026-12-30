# How we know it's good

"It seemed fine when I tried it" isn't enough. Everything that can be better or worse gets a score, and a change that makes a score worse doesn't go in. We learned most of this from two open source projects (both MIT): [Hex](https://github.com/anomalyco/hex), which scores its hearing and typing, and [Bloodshot](https://github.com/anomalyco/bloodshot), which scores pictures.

## The rules

1. **Know the right answer first.** Each case comes with what should happen, written down before the run.
2. **Tune on one half, judge on the other.** Settings are chosen on the practice cases. The rest are kept apart and decide whether it got better. Nobody tunes on those.
3. **Include traps.** Cases where the right thing is to do nothing: noise nobody should answer, a drawing with no fault in it.
4. **A missing answer counts as wrong**, never as skipped.
5. **Same input, before and after.** Report both numbers, the worst cases by name, the time and the memory, not only an average.
6. **Run it more than once.** Models and microphones vary. Compare the old version with itself first: a difference smaller than that means nothing.
7. **Say what it doesn't show.** Made-up voices aren't people, and ten cases aren't a thousand.
8. **Private things stay private.** Real calls can help us find problems, on the computer they happened on and with permission. They never go into the repo and never decide a release.

How the agent reads the board, and how that was scored, is in [the text map](text-map.md).

## What gets a score

| Part | Cases | Scores |
|---|---|---|
| Hearing | sentences in several voices, clean and with noise, music and other people | wrong words, words made up from noise, short answers lost |
| Taking turns | nods, coughs, cut-ins, pauses to think | wrongly stopped, wrongly ignored, answered too early, time to each |
| Only listening to you | two people, a television, its own voice | strangers let through, your words lost, by length |
| Drawing | [the six tasks](diagrams.md), and small edits | faults found by code (overlaps, loose arrows, cut-off text), right things joined, how much moved, things per sentence, seconds of silence |
| Seeing | shapes, arrows, circles, handwriting and sketches made by a script, neat and messy | named right, guessed wrong, said "not sure"; tokens and time |
| Checking itself | good drawings and ones with a planted fault | faults found, false alarms, fixed at the first try |
| Notes and plan | written-out calls with known decisions | decisions caught, made up, put in the wrong list |
| Speed and size | every run | the middle one and the slowest of ten, memory, tokens |

## The voice

Chatterbox Turbo on an M1 Mac mini with 8 GB, its worst case, 28 December 2026. Over 70 sentences of a made-up call:

| | 4 words or fewer | Longer |
|---|---|---|
| First sound (middle / slowest in ten) | 1.5 / 1.9 s | 2.1 / 2.1 s |
| Times real time (middle) | 0.70 | 0.66 |
| Longest the sound ran dry, played as it came | none | 0.3 s |

- **Words wrong: 2.3%** (10 of 428), heard by Parakeet Unified. Most are Parakeet writing "rights" for "writes" or "desk" for "disk".
- **Memory:** the speech process peaks at 1.6 GB with Parakeet and SenseVoice loaded (1.35 GB with Kokoro).
- **Pitch** moves more than Kokoro's: a voice with expression does. It still sounds like one person. The numbers are below.
- **The GPU doesn't help.** ONNX Runtime's CoreML provider takes only about 33 of the decoder's 5,908 steps, and the decoder was no faster.

This Mac is too slow for it by the rule (1.3 times real time, and 12 GB), so it gets Kokoro unless somebody asks for Chatterbox.

The conditioning needs the first 6 seconds of the voice's clip. With 4 seconds the model lost its place and babbled on after the sentence: 65% of words wrong.

### Pitch of short sentences

40 sentences of one to four words and 20 longer ones, each said with three seeds. The voice's usual pitch is 203 Hz, the middle of the longer ones. A sentence strays when the middle pitch of its voiced parts is more than 3 semitones from that.

| | Before the guard | With it |
|---|---|---|
| Short ones that stray (of 120) | 27 (22%) | 20 (17%) |
| of those, deeper | 3, none by more than 4 | 0 |
| More than 7 semitones higher | 8 | 0 |
| Time until a short sentence's sound is ready (mean) | 1.48 s | 1.62 s |
| Long ones that stray (of 60) | 1 | 1 |

- **Short ones stray upwards.** A short sentence in this voice almost never comes out deeper.
- **The guard** says a short sentence again, up to three tries, when it is more than 3 semitones deeper or more than 7 higher, and keeps the closest. It did so for 10 of the 120. Each new try costs more than a second, so trying again for everything past 3 semitones would add about 0.4 s on average. The limit set for it was 0.15 s; this adds 0.14 s.
- **The decoder adds noise of its own.** The same tokens decoded six times ran from 228 to 295 Hz. So a sentence does not sound the same twice, and how it comes out is partly luck.
- **Brightness** (the middle of the spectrum, against the long ones' 1.4 kHz): nineteen in twenty long sentences are within 0.76 to 1.18 of it, short ones within 0.80 to 1.54. The guard does not look at it.

To measure again: `DOODLE_CHATTERBOX=<the model's folder> DOODLE_PITCH=<a file> heavy cargo test --release -p doodle-speech -- --ignored the_pitch_of_many_sentences`.

## Which speech model

`heavy --max 60 scripts/eval words --libri <test-clean>` runs every speech to text model over the same clips: technical talk in several `say` voices with a pause in the middle, the same with a fan on, and 100 clips of LibriSpeech test-clean (CC BY 4.0, fetched from openslr.org and kept out of the repo). Each model is scored twice, reading each pause's sound alone and reading the whole remark again.

Wrong words out of a hundred, and the time for the last reading (middle / the slowest in ten), on an M-series Mac mini with other work running, 28 December 2026:

| Model | Reads again | LibriSpeech | Technical | With a fan | Last reading |
|---|---|---|---|---|---|
| SenseVoice (the old way) | no | 4.8 | 7.9 | 7.8 | 76 / 155 ms |
| SenseVoice | yes | 4.4 | 4.5 | 6.8 | 117 / 295 ms |
| Parakeet Unified 0.6B | yes | 1.9 | 2.0 | 2.3 | 145 / 334 ms |
| Parakeet TDT 0.6B v2 | yes | 2.4 | 2.3 | 2.9 | 143 / 317 ms |
| Parakeet 110M | yes | 2.6 | 3.6 | 5.2 | 51 / 106 ms |

The made-up voices aren't people, and the sentences are our own. LibriSpeech is people reading books aloud, so a real room will be worse.

## Judging pictures

Code finds what code can find. For "is this a good diagram?" there are two more steps:

- **Explain it back.** A model that sees only the picture, not the request, describes what it shows. That's compared with what was asked: which parts and connections came through, which are missing, which are wrong.
- **Side by side.** The old and the new picture are shown without saying which is which, in both orders, and the model picks the clearer one. We check the judge against a person's choices on a small set before we trust it.

The judge is never the model that drew it.

## When it runs

- **On every commit:** the quick ones without models, in seconds.
- **Before anything is merged:** the cases with real speech models, for the parts it touches.
- **Before a release:** everything, with real Claude. It uses up the owner's allowance, so it runs once on purpose, with a fixed set of cases. Each case runs three times.

**The voice and the hearing can only get better.** `scripts/speech-gate` runs in the release workflow and stops it if the code or the models behind either one changed and nobody has compared them since. The comparison is `scripts/eval hearing` (about 90 minutes) and `scripts/eval voice` (about ten). Each one approves its part only when no score got worse than the version before by more than runs of one version differ among themselves. Scores that got worse aren't kept, so they can't become the new normal. What it can't tell is whether you like the voice, or how it does with real people in a real room.

The scores live in the repo as a small table for each version. `scripts/eval` runs them and says plainly what got better, what got worse and what is too close to call.
