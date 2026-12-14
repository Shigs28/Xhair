# Xhair

A tiny crosshair overlay for Windows, made for the game Rust (works with any game).

- Click-through, always on top, never steals focus from the game.
- Redraws only when you change something: ~0% CPU while you play.
- Shows only while the game is the active window (Rust by default, `RustClient.exe`); hides when you
  alt-tab. Turn it off or pick another game's .exe in settings.
- Presets: make as many crosshairs as you like and switch between them.
- Optional hotkeys (show/hide, next/previous preset). None are set by default.

## Use

1. Download `xhair-setup-<version>.exe` from the [Releases](../../releases) page and run it. It installs
   for your user only (no admin needed), adds Xhair to the Start Menu and to Settings > Installed apps
   (uninstall from there), and can start Xhair with Windows. Prefer no install? Grab
   `xhair-portable-<version>.exe` (Portable) instead; it runs from any folder.

   Windows may say "Windows protected your PC" because the installer isn't code-signed:
   click **More info**, then **Run anyway**.
2. The settings window opens. Changes show live on the real crosshair and save automatically.
3. Close or minimize the settings window and Xhair goes to the tray (hidden icons, next to the clock);
   the crosshair stays. Click the tray icon to reopen settings, right-click it for Show / hide or Exit.

Run the game in **Borderless** or **Windowed** mode. Overlays can't draw over exclusive fullscreen.

Settings are stored in `%APPDATA%\Xhair\config.json`.

## Build from source

Needs [Rust](https://rustup.rs).

```
cargo build --release
```

The exe is `target/release/xhair.exe`. To build the installer too, install
[Inno Setup 6](https://jrsoftware.org/isinfo.php) and run:

```
ISCC.exe /DAppVersion=0.1.1 xhair.iss
```

It lands in `target/installer/`.

## Release

Push a version tag and GitHub Actions builds the exe and attaches it to a release:

```
git tag v1.0.0
git push origin v1.0.0
```
