# rushfetch

> **Status: Advanced development** — tahap pengembangan lanjut, fitur inti sudah jalan dan terus disempurnakan.

System info fetch tool cepat untuk Linux, ditulis pakai **Rust** tanpa dependency eksternal. Menampilkan OS, kernel, WM, terminal, CPU, GPU, dan RAM dengan logo ASCII di sebelahnya.

## Fitur

- Deteksi distro dari `/etc/os-release`, kernel dari `/proc/sys/kernel/osrelease`
- Deteksi WM/DE: `XDG_CURRENT_DESKTOP`, env Wayland/X11, dan fallback ke parent process (`mango`, `sway`, `hyprland`, `niri`, `i3`, dll)
- Deteksi CPU (model, jumlah thread, frekuensi max dari `cpufreq`/`cpuinfo`)
- Deteksi GPU dari `/sys/bus/pci/devices` + lookup nama dari `pci.ids` (AMD/Intel/NVIDIA)
- RAM dari `/proc/meminfo` (dipakai/total GiB + persen)
- Logo ASCII custom: `~/.config/rushfetch/logo.txt`, atau flag `--logo`, atau `--no-logo`
- Build release static-friendly, LTO fat, strip, tanpa crate eksternal

## Pemakaian

```fish
rushfetch                    # tampilan default
rushfetch --no-logo          # teks aja
rushfetch --logo ~/logo.txt  # logo custom
rushfetch --version
rushfetch --help
```

Logo custom auto-dibaca dari `~/.config/rushfetch/logo.txt` kalau ada.

## Build & Install

```fish
cd ~/rushfetch
cargo build --release --offline
install -Dm755 target/release/rushfetch ~/.local/bin/rushfetch
```

## File

- `src/main.rs` — deteksi sistem + render logo & info
- `Cargo.toml`, `Cargo.lock` — konfigurasi crate dan profil release
