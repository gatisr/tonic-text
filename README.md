# tonic-text

The text side of the Supertonic TTS tools: per-language normalisation rules (`normalizers.json`), number words, the chunker and book input (`.txt`, `.md`, `.html`, `.docx`, `.epub`). Pure Rust, no server or model dependencies, so it also builds for WebAssembly.

Used by [tonic-studio](https://github.com/gatisr/tonic-studio)

```
cargo test
MODELS_DIR=/path/to/models cargo test -- --ignored   # needs onnx/unicode_indexer.json
```

MIT, see [LICENSE](LICENSE).
