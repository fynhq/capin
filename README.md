<p align="center">
  <img src="assets/icon/capin_icon_1024.png" alt="Capin logo" width="160" />
</p>

# Capin

Capin is a screenshot, annotation, pin, OCR, scrolling-capture, and screen-recording tool for Windows 10+ and macOS 13+. One hotkey captures a region, window, or element; annotate it in place, pin the result, copy recognized text, stitch long pages, or record an MP4 — simple, fast, native.

Window captures keep the system-style shadow and padding. Region captures can set their own corner radius and shadow. The tray app idles at about 5 MB on Windows 11 (release build); memory rises during a capture and settles back down afterwards. Everything is processed locally — no upload, no telemetry.

English | [中文](doc/README.zh-CN.md) | [日本語](doc/README.ja.md) | [한국어](doc/README.ko.md) | [Deutsch](doc/README.de.md) | [Français](doc/README.fr.md) | [Español](doc/README.es.md) | [Português](doc/README.pt.md) | [Русский](doc/README.ru.md)

## Install

**Windows** — Download `Capin_Windows_<arch>_v<version>_setup.exe` from [Releases](https://github.com/fynhq/capin/releases) and run it. Setup installs per-user and needs no administrator rights; the portable `..._<arch>_...zip` extracts to a folder, run `Capin.exe` from inside it. The build is unsigned: if SmartScreen appears, choose **More info → Run anyway**.

**macOS** — Download the dmg, drag `Capin.app` to `/Applications` (or `~/Applications`), and launch the app, not the binaries inside `Contents/MacOS`. The build is unsigned without notarization; if macOS blocks it, remove the quarantine flag:

```sh
xattr -d -r com.apple.quarantine /Applications/Capin.app
```

Element detection needs Accessibility permission under **System Settings → Privacy & Security**. After each new version is installed, clear the old grants in Terminal, then re-authorize in Capin under Settings → General → Permissions (restart Capin after granting Screen Recording):

```sh
tccutil reset Accessibility io.github.fynhq.capin
tccutil reset ScreenCapture io.github.fynhq.capin
```

**Upgrade and uninstall** — Settings stay in the user data directory; captures and recordings go to the Pictures and Videos folders until removed manually. There is no auto-update: on Windows run the new setup over the existing install (or replace the portable folder); on macOS replace the app, remove the quarantine flag again, and re-authorize. To uninstall, use Settings → Apps on Windows (or delete the portable folder) and delete the app on macOS. Each release includes `SHA256SUMS`; verify with `sha256sum -c SHA256SUMS` (on macOS use `shasum -a 256 -c SHA256SUMS`).

## Usage

- **Start a capture** — click the tray icon, use the menu, or press the global hotkey. Hover to pick a window or element, scroll to change level, drag a region, or click empty desktop for the full display. Hold Ctrl for window-only mode and click to annotate; Esc, Cmd/Ctrl+W/Q, or the capture hotkey again cancels; right-click confirms an annotation without exiting.
- **Selection and annotation** — press `R` to cycle free / 1:1 / 4:3 / 16:9; the magnifier shows pixel color and size (`Shift` switches hex/RGB, `C` copies the value). Annotate in the overlay with rectangle/ellipse, arrows, highlighter, text, blur, numbered badges, or spotlight; region captures can resize the export frame afterwards and keep outside objects hidden until it grows. Enter copies; Space hides the toolbar, F1 shows shortcuts, F5 refreshes only the base image.
- **Editor** — `Ctrl/Cmd+C/S` copies/saves; objects can be moved, resized, copied/pasted, deleted and restyled; right-click or Esc leaves the current tool. Pins support crop/rotate/flip; scrolling captures support crop and `Ctrl/Cmd+wheel` zoom, `Space+drag` pan, `Ctrl/Cmd+0/1` fit/100%.
- **Pins** — always on top, opacity, smooth zoom, rotation, multiple pins, click-through, restart restore, annotation and automatic OCR; drag from blank areas or edges, Alt+drag anywhere; Esc closes; `Ctrl/Cmd+C/V/S` copies, pastes a new pin, and saves the whole pin when no text is selected; F1 shows shortcuts; the right-click menu offers rotate, edit, click-through, settings and close; hovering a recognized QR code or barcode opens or copies it; the pin hotkey walks one timeline of screenshots and copied images from the last 7 days (or flashes the current pin).
- **Recording** — select a region or hover a window and click record; 3-second countdown, F9 pause/resume, F10 stop; MP4 via the system encoder (H.265/HEVC preferred, H.264 fallback) at 30 fps, no audio or camera; the cursor is always captured and the demo highlight is configurable; stop saves one MP4 and can open its folder.
- **Settings** — save folders, filename template, hotkeys, launch at login, language, the annotation uniform-color toggle, pin OCR, and the recording demo cursor/highlight color live in Settings; annotation colors and widths are chosen in the editor toolbar. All data stays local; there is no telemetry, cloud service, or account.

## Build from source

Requires a stable Rust toolchain (1.99+; CI pins 1.100.0). `cargo build` and `cargo test` cover the cross-platform core:

```sh
cargo build --release
cargo test
```

Windows/macOS platform layers and official packages are built by CI on the matching OS.

## License

Released under the MIT License. See [LICENSE](LICENSE).
