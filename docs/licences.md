# Licences

doodle-with-me is MIT. Here is everything else that ends up on your computer, and whose it is.

## The speech models

Setup downloads these. We don't pack them into anything. Each one comes from one fixed address at one fixed revision and is checked against its fingerprint in [`speech/models.json`](../speech/models.json).

| Model | Does | Licence | Where the licence is | Where the files come from |
| --- | --- | --- | --- | --- |
| Parakeet Unified English 0.6B by NVIDIA, ONNX files by csukuangfj (sherpa-onnx) | speech to text, 664 MB | NVIDIA Open Model License | [NVIDIA's page](https://www.nvidia.com/en-us/agreements/enterprise-software/nvidia-open-model-license/) | [an ONNX build](https://huggingface.co/csukuangfj2/sherpa-onnx-nemo-parakeet-unified-en-0.6b-int8-non-streaming/tree/8c3a10fb13408c7a7054f6898958bf1c64a8d6c7) |
| SenseVoiceSmall by FunAudioLLM / FunASR, Alibaba Group | speech to text if you pick it, 240 MB | FunASR Model Open Source License 1.1 | [with SenseVoice's note on it](https://github.com/QwenAudio/SenseVoice/blob/995f3f014d60436dd3f0272b1cad4daa6a46d35c/MODEL_LICENSE.md) | [csukuangfj's ONNX build](https://huggingface.co/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/tree/2365baeacb507f821a0c8120fcee3d484dba7a07) |
| Chatterbox Turbo by Resemble AI | the voice, 387 MB | MIT | [the model's page](https://huggingface.co/ResembleAI/chatterbox-turbo-ONNX) | [Resemble AI's ONNX build](https://huggingface.co/ResembleAI/chatterbox-turbo-ONNX/tree/d21799bd0354adb85e348b8a0442a8405110a2cf) |
| Kokoro-82M by hexgrad | the voice on smaller computers, 93 MB | Apache-2.0 | [the model's page](https://huggingface.co/hexgrad/Kokoro-82M) | [onnx-community's ONNX build](https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/tree/1939ad2a8e416c0acfeecc08a694d14ef25f2231) |
| Silero VAD by the Silero Team | hearing you start and stop | MIT | [in the source](../speech/src/ears/silero/SILERO_LICENSE) | inside the program |

Worth knowing about the FunASR licence, which is not a standard one:

- You may use, copy, change and share the model, also for money. You have to say who made it and keep its name.
- Clause 4.2 says that running the model down unfairly ("unjustified denigration") ends your licence.
- Its "which country's law" line was never filled in.
- Kokoro's training data includes some audio under CC BY 3.0 and 4.0, listed on the model's page.

## The voice

Chatterbox can copy a voice from a few seconds of sound. doodle-with-me doesn't let it: the part that listens to a voice is never downloaded, and the one voice it speaks in is built into the program. That voice was made by `scripts/make-voice` from six seconds of our own Kokoro Heart, never from a person.

This build of Chatterbox puts no watermark in the sound, so nothing marks what it says as made by a computer.

## Inside the programs

The package for your computer carries `THIRD-PARTY-NOTICES.txt` with every licence text: the Rust crates (MIT, Apache-2.0, ISC and BSD), the packages in the board page, Excalidraw among them (MIT), ONNX Runtime (MIT), the Silero model and ELK. `scripts/notices.py` makes it from what was built.

ELK sets out new diagrams. It is the unchanged file from [elkjs](https://github.com/kieler/elkjs) 0.12.2, under the Eclipse Public License 2.0. The file, its licence and where to get the source are in [`app/vendor/elkjs`](../app/vendor/elkjs/README.md).

## Fonts in the board

The board page carries Excalidraw's fonts.

| Font | Licence |
| --- | --- |
| Excalifont, Virgil, Nunito, Lilita One, Assistant, Liberation Sans, Cascadia Code | SIL Open Font License 1.1 |
| Comic Shanns | MIT |

## Not shipped

espeak-ng turns words into sounds for the voice. It is GPL, so we don't ship it. Setup offers to run `brew install espeak-ng`, and the voice runs it as a program of its own. Only Kokoro uses it, so with `--voice chatterbox` it isn't asked for.
