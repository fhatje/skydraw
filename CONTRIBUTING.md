# Contributing to Overmark

Thanks for your interest in contributing! Overmark is an MIT-licensed open-source project and we aim to keep the codebase clean, modular, and welcoming.

## Development Workflow

1. Fork the repository and create a topic branch from `main`.
2. Install dependencies:
   ```bash
   npm install
   ```
3. Run the app in dev mode:
   ```bash
   npm run tauri dev
   ```
4. Before opening a Pull Request, ensure all checks pass:
   ```bash
   npm run typecheck
   npm run lint
   npm test
   cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
   cargo test --manifest-path src-tauri/Cargo.toml
   ```

## Design Principles

- **Lightweight first**: Prefer native Rust crates and lean web dependencies over heavy runtimes.
- **Strict schema parity**: Any change to the Annotation Protocol must stay synchronized between `src-tauri/src/annotations/schema.rs` and `src/schema/annotations.ts`, covered by round-trip tests.
- **Privacy by design**: Never persist API keys or tokens in plaintext config files; never send screenshots without explicit user intent or an active, visibly indicated capture mode.
- **Cross-platform hygiene**: Isolate OS-specific code under `src-tauri/src/platform/` with clean `#[cfg(target_os = ...)]` boundaries.

## Code of Conduct

Please follow our [Code of Conduct](CODE_OF_CONDUCT.md) in all interactions.
