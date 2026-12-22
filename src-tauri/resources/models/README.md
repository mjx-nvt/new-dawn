# Bundled models

`ggml-silero-v5.1.2.bin` — Silero VAD v5.1.2 converted for whisper.cpp's built-in VAD.
- Source: https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v5.1.2.bin
- Size: 885 098 bytes · SHA-256: 29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf (checked by a unit test in `kernel/ai/models.rs`)
- Licence: MIT (Silero VAD, https://github.com/snakers4/silero-vad)

`voices/` — who spoke (0.12.8, D-094): pyannote speaker-diarization-community-1 as converted to Core ML by Fluid Inference for FluidAudio — `Segmentation.mlmodelc`, `FBank.mlmodelc`, `Embedding.mlmodelc`, `PldaRho.mlmodelc` and `plda-parameters.json`, run by the `newdawn-voices` helper (`helpers/voices`).
- Source: https://huggingface.co/FluidInference/speaker-diarization-coreml at commit df2625ac79a7ac6b65ad868fee6d80f320da4232 (the commit FluidAudio 0.18.8 pins), those files only
- 21 files, 21 599 417 bytes · folder digest 6731f5994d15627573a32616a3955726a04b9eeaecec5324b6495a30078f9862 (SHA-256 of the sorted "path sha256" lines; checked by a unit test in `kernel/ai/speakers.rs`)
- Licence: CC-BY-4.0 (https://creativecommons.org/licenses/by/4.0/). Modified (Core ML) conversions by Fluid Inference of pyannote's speaker-diarization-community-1 (pyannote; WeSpeaker voice prints), with PLDA parameters from Brno University of Technology / BUT Speech@FIT. `voices/NOTICE.md` ships with them.

Shipped inside the app as `Contents/Resources/models/` (see `tauri.conf.json` → `bundle.resources`), so users never download it. Whisper models are too large to bundle and are downloaded in Settings → Models (D-014).
