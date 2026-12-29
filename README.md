# SnapLite

An ultra-fast, lightweight, and deeply customizable Lightshot replacement written in pure Rust (`windows-sys` + GDI DIBSection) for Windows.

## Why SnapLite?

| Capability | Lightshot | SnapLite |
|---|---|---|
| **Runtime & Memory** | Legacy C++/Qt + heavy hooks | Pure Win32 + top-down 32bpp DIBSection (~2 MB idle RAM, 0% idle CPU) |
| **Multi-Monitor & DPI** | Often blurry/offset on mixed DPI | Per-Monitor DPI v2 (`DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`) across full virtual desktop |
| **Screen Freeze Latency** | Noticeable delay | Single `BitBlt(SRCCOPY \| CAPTUREBLT)` + precomputed dimmed backdrop |
| **Window Detection** | Manual drag only | Smart hover detection (`DWMWA_EXTENDED_FRAME_BOUNDS`) — click any window to snap |
| **Annotations** | Basic pen/arrow/text | Select/Move (`V`), Pen (`P`), Line (`L`), Arrow (`A`), Rect (`R`), Ellipse (`E`), Highlighter (`H`), Text (`T`), Step Counter (`N`), Pixelate (`M`), Blur (`B`), Eyedropper (`I`), Checkmark (`K`), Cross (`X`), Insert/Paste Images (`G` / `Ctrl+V`), Fill toggle (`F`), Undo/Redo |
| **Pin to Screen** | Not built in | Floating always-on-top reference windows (`Ctrl+P` or `Ctrl+Shift+P` from clipboard) with scroll-wheel opacity |
| **Customization** | Fixed purple/white look | 5 built-in themes + custom accent/dim/border styles, toolbar scale, rebindable hotkeys, filename templates, and live `config.json` |

---

## Shortcuts

### Global Hotkeys (customizable in Settings)
- **`PrintScreen`** *(or **`Ctrl+Shift+S`** fallback if Windows 11 Snipping Tool owns PrtSc)* — Capture Region
- **`Ctrl+PrintScreen`** — Instant Fullscreen Capture (copy + quick save)
- **`Alt+PrintScreen`** — Instant Active Window Capture (copy + quick save)
- **`Ctrl+Shift+P`** — Pin Clipboard Image to Screen

### Overlay Editor Shortcuts
- **Mouse Drag** — Select region (`Shift` locks 1:1 square)
- **Click Window** — Auto-snap hovered window
- **Drag 8 Handles** — Resize selection (`Shift` locks square)
- **Arrow Keys** — Nudge selection `1px` (`Shift+Arrows` nudges `10px`)
- **Hold `Space`** — Temporarily switch to Move/Select tool
- **`V` / `P` / `L` / `A` / `R` / `E` / `H` / `T` / `N` / `M` / `B` / `I` / `K` / `X`** — Switch tool
- **`G`** / **`Ctrl+O`** — Insert an image from file (`PNG`, `JPEG`, `BMP`, `ICO`) onto the screenshot
- **`Ctrl+V`** — Paste an image from clipboard (supports transparent `PNG`, copied Explorer files, and `CF_DIB`)
- **Image Corner Handles** — Drag to resize placed images (aspect-locked; hold `Shift` to free-stretch)
- **`F`** — Toggle Rectangle / Ellipse fill
- **`C`** — Copy pixel color under cursor (`HEX` / `RGB` / `HSL`)
- **Mouse Wheel** — Adjust stroke width, font size, pixelate/blur strength, or scale selected image
- **`Ctrl+Z` / `Ctrl+Y`** — Undo / Redo (including moves, resizes, inserts, and deletes)
- **`Delete` / `Backspace`** — Remove selected annotation/image (`Delete` with nothing selected clears all)
- **`Ctrl+A`** — Select entire virtual screen
- **`Enter`** — Execute configured action (Copy & Close / Quick Save / Both)
- **`Ctrl+C`** — Copy to Clipboard
- **`Ctrl+S`** — Quick Save to Screenshots folder
- **`Ctrl+Shift+S`** — Save As... (`PNG`, `JPEG`, `BMP`, `ICO`)
- **`Ctrl+P`** — Pin selection as floating always-on-top window
- **`Esc`** / **Right-click** — Clear selection or cancel capture

---

## CLI Flags

```text
snaplite.exe                      Open SnapLite Control Hub & start tray daemon (or bring Hub to front)
snaplite.exe --tray               Start quietly in the system tray (used for Windows startup)
snaplite.exe --capture            Trigger region capture immediately
snaplite.exe --fullscreen         Capture full virtual desktop and save + copy
snaplite.exe --window             Capture foreground window and save + copy
snaplite.exe --settings           Open the Control Hub & Settings window
snaplite.exe --portable           Use ./config.json and ./Captures next to snaplite.exe
snaplite.exe --config <path>      Use a custom config.json path
snaplite.exe --write-default-config <path>
```

---

## Configuration (`config.json`)

By default SnapLite reads `%APPDATA%\SnapLite\config.json`, or `./config.json` next to `snaplite.exe` when `--portable` is passed or `./config.json` exists in the executable folder. See [`config.example.json`](config.example.json) for all fields, including:
- `theme_preset`: `"MidnightIndigo"`, `"ClassicLightshot"`, `"CyberEmerald"`, `"NordFrost"`, `"SolarLight"`, or `"Custom"`
- `theme.border_style`: `"Solid"`, `"Dashed"`, or `"Glow"`
- `output.filename_pattern`: supports `{YYYY}`, `{MM}`, `{DD}`, `{HH}`, `{mm}`, `{ss}`, `{unix}`, `{w}`, `{h}`, `{n}`

---

## Building from Source

On Windows (`x86_64-pc-windows-msvc`):
```powershell
cargo build --release
```

Cross-compiling from Linux / WSL (`x86_64-pc-windows-gnu` with self-contained `rust-lld`):
```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```
