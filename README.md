# rushfetch

Fast, zero-dependency system info fetch tool written in Rust for Arch Linux.

## Features
- Zero dependencies (pure `std`)
- Custom ASCII logo via `--logo` or `~/.config/rushfetch/logo.txt`
- Reads `/proc` and `/sys` directly (fast, no subprocess)

## Build
```bash
cargo build --release
