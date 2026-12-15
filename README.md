# 🌲 FactFetch (Vibe coded entirely)

![FactFetch Preview](preview2.jpg)

### Resource Footprint (`2.5 MB` RAM · `0.0%` CPU)
![FactFetch Resource Usage](preview.jpg)

A fast, minimalist, zero-dependency real-time TUI system monitor & hardware spec viewer written in pure Rust (`2.5 MB` RAM · `0.0%` CPU).

## Features
- **Real-Time Live Gauges:** CPU, RAM, Swap, Disk, and Network rates updating every `0.8s`
- **Dynamic Color Thresholds:** Progress bars shift from **Sage** (`<60%`) -> **Amber** (`60-82%`) -> **Coral** (`>82%`)
- **Zero Dependencies:** Uses only Rust `std` and native Linux `/proc` & `/sys` interfaces

## Quick Install (Pre-Compiled Linux x86_64 Binary — No Rust Needed)

```sh
mkdir -p ~/.local/bin && curl -fsSL "https://github.com/Y0kai0/FactFetch./releases/latest/download/factfetch-linux-x86_64" -o ~/.local/bin/factfetch && chmod +x ~/.local/bin/factfetch && ~/.local/bin/factfetch
```

## Build From Source (Any Architecture — Requires `rustc`)

```sh
rm -rf /tmp/ff && git clone --depth 1 https://github.com/Y0kai0/FactFetch. /tmp/ff && mkdir -p ~/.local/bin && rustc -O -C strip=symbols /tmp/ff/factfetch.rs -o ~/.local/bin/factfetch && rm -rf /tmp/ff && ~/.local/bin/factfetch
```

Make sure `~/.local/bin` is in your `PATH`, then run `factfetch` anytime. Press `q` or `Esc` to quit.
