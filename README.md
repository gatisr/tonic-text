# tonic-text

The text side of the Supertonic TTS tools: per-language normalisation rules (`normalizers.json`), number words, the chunker and book input (`.txt`, `.md`, `.html`, `.docx`, `.epub`). Pure Rust, no server or model dependencies, so it also builds for WebAssembly.

Used by [tonic-studio](https://github.com/gatisr/tonic-studio)

```
cargo test
MODELS_DIR=/path/to/models cargo test -- --ignored   # needs onnx/unicode_indexer.json
```

## Trying changes in a project that uses it

Projects pin this crate by git `rev`. To build one against your local checkout instead, add this flag to any cargo command there (nothing to remember to switch off; adjust the path):

```
cargo test --config 'patch."https://github.com/gatisr/tonic-text".tonic-text.path="../tonic-text"'
```

This rewrites that project's `Cargo.lock` to a path entry; the next cargo run without the flag restores it, so do not commit the lockfile in that state. When the change is good: push here, then bump `rev` in the project and run `cargo update -p tonic-text`.

MIT, see [LICENSE](LICENSE).
