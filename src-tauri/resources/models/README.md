# Bundled models

`ggml-silero-v5.1.2.bin` — Silero VAD v5.1.2 converted for whisper.cpp's built-in VAD.
- Source: https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v5.1.2.bin
- Size: 885 098 bytes · SHA-256: 29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf (checked by a unit test in `kernel/ai/models.rs`)
- Licence: MIT (Silero VAD, https://github.com/snakers4/silero-vad)

`pyannote-segmentation-3.0.onnx` — pyannote segmentation 3.0 as exported for sherpa-onnx: finds who speaks when (0.12.7, D-093).
- Source: https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0/resolve/9403a6902bb58e3d5ae8c7e77c3422de279db2e0/model.onnx
- Size: 5 992 913 bytes · SHA-256: 220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079 (checked by a unit test in `kernel/ai/speakers.rs`)
- Licence: MIT (pyannote.audio, https://github.com/pyannote/pyannote-audio)

Shipped inside the app as `Contents/Resources/models/` (see `tauri.conf.json` → `bundle.resources`), so users never download it. Whisper models and the speaker-voice model (TitaNet, 101 MB) are too large to bundle and are downloaded in Settings → Models (D-014).
