<p align="center">
  <img src="../assets/icon/capin_icon_1024.png" alt="Capin logo" width="160" />
</p>

# Capin

Capin ist ein Werkzeug für Screenshots, Anmerkungen, Anheften, OCR, lange Aufnahmen und Bildschirmaufzeichnung für Windows 10+ und macOS 13+. Ein Hotkey erfasst einen Bereich, ein Fenster oder ein Element; annotiere direkt im Bild, hefte das Ergebnis an, kopiere erkannten Text, setze lange Seiten zusammen oder zeichne ein MP4 auf — einfach, schnell, nativ.

Fensteraufnahmen behalten den systemüblichen Schatten und Rand. Bereichsaufnahmen können eigenen Eckenradius und Schatten festlegen. Das Tray-App belegt unter Windows 11 im Leerlauf etwa 5 MB (Release-Build); während einer Aufnahme steigt der Speicher und pendelt sich danach wieder ein. Alles wird lokal verarbeitet — kein Upload, keine Telemetrie.

[English](../README.md) | [中文](README.zh-CN.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | Deutsch | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Русский](README.ru.md)

## Installation

**Windows** — Lade `Capin_Windows_<arch>_v<version>_setup.exe` von der [Releases-Seite](https://github.com/fynhq/capin/releases) herunter und führe sie aus. Das Setup installiert pro Benutzer und benötigt keine Administratorrechte; die portable `..._<arch>_...zip` wird entpackt, danach `Capin.exe` darin starten. Der Build ist nicht signiert: Erscheint SmartScreen, wähle **Weitere Informationen → Trotzdem ausführen**.

**macOS** — Lade das dmg herunter, ziehe `Capin.app` nach `/Applications` (oder `~/Applications`) und starte die App, nicht die Binärdateien in `Contents/MacOS`. Der Build ist unsigniert und nicht notarisiert; blockiert macOS ihn, entferne das Quarantäne-Flag:

```sh
xattr -d -r com.apple.quarantine /Applications/Capin.app
```

Die Elementerkennung benötigt die Bedienungshilfen-Berechtigung unter **Systemeinstellungen → Datenschutz & Sicherheit**. Nach jeder neuen Version lösche die alten Freigaben im Terminal und erteile sie in Capin unter Einstellungen → Allgemein → Berechtigungen erneut (nach der Freigabe der Bildschirmaufnahme Capin neu starten):

```sh
tccutil reset Accessibility io.github.fynhq.capin
tccutil reset ScreenCapture io.github.fynhq.capin
```

**Upgrade und Deinstallation** — Einstellungen bleiben im Benutzerdatenverzeichnis, Aufnahmen und Aufzeichnungen landen in den Bilder- bzw. Videos-Ordnern, bis sie manuell gelöscht werden. Es gibt kein Auto-Update: Unter Windows das neue Setup über die bestehende Installation ausführen (oder den portablen Ordner ersetzen); unter macOS die App ersetzen, das Quarantäne-Flag erneut entfernen und neu autorisieren. Zum Deinstallieren unter Windows Einstellungen → Apps verwenden (portable: Ordner löschen), unter macOS die App löschen. Jedes Release enthält `SHA256SUMS`; prüfe mit `sha256sum -c SHA256SUMS` (unter macOS `shasum -a 256 -c SHA256SUMS`).

## Verwendung

- **Aufnahme starten** — Klicke das Tray-Symbol, nutze das Menü oder drücke den globalen Hotkey. Fahre über ein Fenster oder Element, scrolle für die Ebene, ziehe einen Bereich auf oder klicke auf leeren Desktop für den ganzen Bildschirm. Halte Ctrl für den Fenstermodus und klicke zum Anmerken; Esc, Cmd/Ctrl+W/Q oder erneut der Aufnahme-Hotkey bricht ab; Rechtsklick bestätigt eine Anmerkung ohne zu beenden.
- **Auswahl und Anmerkungen** — `R` wechselt zwischen frei / 1:1 / 4:3 / 16:9; die Lupe zeigt Pixelfarbe und -größe (`Shift` wechselt Hex/RGB, `C` kopiert den Wert). Annotiere im Overlay mit Rechteck/Ellipse, Pfeilen, Textmarker, Text, Weichzeichnen, Nummern-Badges oder Spotlight; Bereichsaufnahmen können den Exportrahmen später anpassen und behalten Objekte außerhalb verborgen. Enter kopiert; Space blendet die Werkzeugleiste aus, F1 zeigt Kürzel, F5 aktualisiert nur das Basisbild.
- **Editor** — `Ctrl/Cmd+C/S` kopiert/speichert; Objekte lassen sich verschieben, skalieren, kopieren/einfügen, löschen und umstylen; Rechtsklick oder Esc verlässt das aktuelle Werkzeug. Anheftungen unterstützen Zuschneiden/Drehen/Spiegeln; lange Aufnahmen unterstützen Zuschneiden und `Ctrl/Cmd+Rad`-Zoom, `Space+Ziehen`-Verschieben, `Ctrl/Cmd+0/1` Einpassen/100%.
- **Anheftungen** — immer im Vordergrund, Deckkraft, weicher Zoom, Drehung, mehrere Anheftungen, Klickdurchlass, Wiederherstellung nach Neustart, Anmerkungen und automatische OCR; Ziehen an leeren Stellen oder Kanten, Alt+Ziehen überall; Esc schließt; `Ctrl/Cmd+C/V/S` kopiert, fügt eine neue Anheftung ein und speichert die ganze Anheftung, wenn kein Text ausgewählt ist; F1 zeigt Kürzel; das Kontextmenü bietet Drehen, Bearbeiten, Klickdurchlass, Einstellungen und Schließen; beim Überfahren eines erkannten QR- oder Barcodes lässt er sich öffnen oder kopieren; der Anheftungs-Hotkey durchläuft eine Zeitachse der Screenshots und kopierten Bilder der letzten 7 Tage (oder lässt die aktuelle Anheftung blinken).
- **Aufzeichnung** — Wähle einen Bereich oder fahre über ein Fenster und klicke auf Aufzeichnen; 3-Sekunden-Countdown, F9 Pause/Fortsetzen, F10 Stopp; MP4 über den System-Encoder (H.265/HEVC bevorzugt, H.264 als Fallback) mit 30 fps, ohne Audio oder Kamera; der Cursor wird immer aufgezeichnet, das Demo-Highlight ist konfigurierbar; Stopp speichert ein MP4 und kann den Ordner öffnen.
- **Einstellungen** — Speicherordner, Dateinamensvorlage, Hotkeys, Start bei Anmeldung, Sprache, einheitliche Anmerkungsfarbe, Anheftungs-OCR und Demo-Cursor/-Highlight-Farbe der Aufzeichnung befinden sich in den Einstellungen; Anmerkungsfarben und -breiten wählst du in der Editor-Werkzeugleiste. Alle Daten bleiben lokal; es gibt keine Telemetrie, keinen Cloud-Dienst und kein Konto.

## Aus dem Quellcode bauen

Erfordert eine stabile Rust-Toolchain (1.99+; CI nutzt 1.100.0). `cargo build` und `cargo test` decken den plattformübergreifenden Kern ab:

```sh
cargo build --release
cargo test
```

Windows-/macOS-Plattformschicht und offizielle Pakete werden von der CI auf dem jeweiligen OS gebaut.

## Lizenz

Veröffentlicht unter der MIT-Lizenz. Siehe [LICENSE](../LICENSE).
