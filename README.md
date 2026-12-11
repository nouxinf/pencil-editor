# Pencil

A small, fast code editor. Rust and egui.

## Build

```sh
cargo build --release
```

The Windows program is `target\release\pencil.exe`.

## Run

```sh
cargo run --release
```

Pencil starts only as a release build. A debug build stops at once and asks for
the release program, so every run uses the optimized code.

## Tests

```sh
cargo test
```
