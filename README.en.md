# RustKey

[Tiếng Việt](README.md) | **English**

A Vietnamese input method written in Rust, with a WinUI 3 settings UI (built on
[`windows-reactor`](https://docs.rs/windows-reactor)).

## Features

- Telex, VNI, Simple Telex 1/2 input methods; new/old tone placement style; free tone marking.
- Spell checking, automatic restoration of invalid words, temporarily disabling
  spell checking / the input method with Ctrl/Alt.
- Macros (text shortcuts), auto-capitalized macros, capitalizing the first letter of a sentence.
- Customizable Vietnamese/English toggle hotkey (default Ctrl + Shift) with a sound cue.
- Smart switching: remembers the language per application.
- Exclude apps under **Tuỳ chỉnh → Loại trừ ứng dụng**: choose a running app or
  a Start menu shortcut, or browse for an `.exe` file. RustKey leaves keys alone
  in excluded apps in both hook and IME modes. Exclusions are matched by the
  full executable path, not just the filename.
- Clipboard typing: pastes text instead of sending Unicode keystrokes, for Linux
  apps running through WSLg (and RemoteApp) that only accept key codes. *Auto*
  mode only applies to `msrdc.exe` windows; *Always* applies to every app. The
  paste key is configurable (Ctrl+V, Ctrl+Shift+V for terminals, Shift+Insert).
  The previous clipboard content is restored after typing, and the pasted text
  is kept out of the Windows clipboard history.
- System tray icon with a quick menu; start with Windows.
- The application and settings-window icon use the landing page's purple
  Command logo. The tray retains its Vietnamese/English status indicators.
  The vector source is `crates/rustkey-windows/assets/icon.svg`; the Command
  glyph is from Lucide under the ISC license (see `assets/icon-LICENSE.txt`
  in the same crate).
- **Typing through an IME (TSF)**, optional: RustKey can be installed into
  Windows as a real keyboard (`rustkey_tsf.dll`, selectable in the language bar
  via `Win + Space`). In apps using the RustKey keyboard, the text being typed
  is a TSF *composition* edited directly by the engine instead of replaying
  keys with `SendInput`. Other apps (and when the IME is not installed) keep
  using the hook-based approach, so all existing features still work. See
  [Typing through an IME](#typing-through-an-ime-tsf).

## Structure

```
crates/
  rustkey-engine/    Platform-independent engine (no OS dependency, no unsafe)
  rustkey-windows/   Windows app: keyboard hook, system tray, WinUI 3 UI
  rustkey-tsf/       TSF text service (IME): rustkey_tsf.dll
```

- **`rustkey-engine`**: `Engine` is the typing state machine;
  `Processor` wraps the engine, handles hotkeys and macros, and
  returns a list of `OutputOp` (`Backspace`, `Char`, `Key`) that any platform
  can replay.
- **`rustkey-tsf`** (`rustkey_tsf.dll`): an in-process COM server for the Text
  Services Framework. `session.rs` is pure logic (rebuilds the typed text from
  `OutputOp`, with tests); `service.rs` maps it onto the TSF composition
  (`ITfKeyEventSink`, `ITfEditSession`); `registry.rs` registers the COM class
  and keyboard profile; `activity.rs` tells `rustkey.exe` which processes are
  typing through the IME.
- **`rustkey-windows`** (`rustkey.exe`):
  - `rustkey.exe`: runs in the system tray, installs `WH_KEYBOARD_LL` /
    `WH_MOUSE_LL` hooks, replays output with `SendInput` and opens the settings
    window. Double-click the tray icon to reopen settings.
  - `rustkey.exe --background`: tray only, no settings window (used when
    starting with Windows).
  - `rustkey.exe --settings`: the WinUI 3 settings window (separate process), a
    fixed 760px-wide window laid out like the landing page preview: an icon
    rail on the left (Typing, Text shortcuts, More options), a large page title
    with a VI/EN switch and a status bar summing up the current mode. Brand
    purple colors follow the system light/dark theme. On save it
    writes the config file and tells the tray process to reload; conversely the
    window updates itself when the tray changes the config (e.g. toggling
    Vietnamese/English with the hotkey).
  - `bundle.rs`: extracts the Windows App Runtime embedded in the exe for the
    settings window.
  - `clipboard.rs`: the clipboard typing flow. Text is placed on the clipboard
    using *delayed rendering* and the data is only handed to the target process
    (clipboard monitors are ignored). While waiting for the paste, subsequent
    keys are held back and replayed in the original order.

Settings are stored in `%APPDATA%\RustKey\settings.json` and macros in
`%APPDATA%\RustKey\macros.txt`.

## Build & run

Build requirements: stable Rust (edition 2024) with the MSVC toolchain. On the
first build, `windows-reactor-setup` downloads the Windows App Runtime NuGet
package (cached in `%LOCALAPPDATA%\windows-reactor-setup`).
If the runtime download is interrupted, the cache may contain an incomplete
NuGet package or an empty extraction directory. Restore the affected package
and its extracted runtime before rebuilding. Builds fail if the runtime cannot
be embedded, rather than producing an executable whose settings cannot open.

```powershell
cargo build --release
.\target\release\rustkey.exe            # run the input method
.\target\release\rustkey.exe --settings # open settings
cargo test --workspace
```

### Typing through an IME (TSF)

`cargo build --release` also produces `target\release\rustkey_tsf.dll`. To use it:

1. Place `rustkey_tsf.dll` next to `rustkey.exe`.
2. Right-click the tray icon → **Install RustKey IME…** (or run
   `rustkey.exe --install-ime`). Administrator rights are required: the DLL is
   copied to `%ProgramFiles%\RustKey\` and registered with `DllRegisterServer`.
3. Select the **RustKey** keyboard in the language bar (`Win + Space`), under
   English (US). Uninstall via **Uninstall RustKey IME…** or
   `rustkey.exe --uninstall-ime`.

How it works together with `rustkey.exe`:

- The `rustkey.exe` hook leaves keys to the IME when the focused control's
  thread is using the RustKey text service.
  If an older installed DLL only reports activity for the whole process, the
  hook honors that signal too so both components do not handle the same keys.
- Windows Terminal, Windows console windows, and WSLg/RemoteApp automatically
  use the hook without changing the mode of other apps. The browser workaround
  is not applied in Windows terminals. This rule does not include IDE-integrated
  terminals.
- When RustKey starts in IME mode or you switch to it, RustKey offers to update
  an existing installation if the registered DLL is missing or differs from
  the bundled DLL. After updating the IME, fully quit and reopen any apps that
  already loaded it.
- The **"Typing through the Windows input method" switch** (settings window,
  More options page, System section; or the "Typing
  through IME" item in the tray menu) toggles between *IME (TSF)* and *Keyboard
  hook*. When switching to Hook, any live IME word is committed before the
  original key is passed through. The value is stored in `settings.json` (`typing_mode`:
  `"ime"` by default or `"hook"`) and takes effect immediately without
  restarting apps.
- The IME reads the same `settings.json` / `macros.txt` and reloads them when
  the files change. The Vietnamese/English hotkey in the IME writes back to
  `settings.json` and notifies the tray process to update its icon.
- Enter, Tab, arrows, and application shortcuts commit the current word. The
  application receives the original key, not a simulated replacement. If an
  app rejects a TSF edit before any text is written, the original key still
  reaches it.

Limitations: it does not work in UWP/AppContainer apps or on the sign-in
screen; the engine assumes a US keyboard; the text being typed is not
underlined; the default Ctrl + Shift hotkey may clash with the Windows keyboard
layout switch (change one of them); after updating the DLL, running apps must
be reopened to load the new version.

### Distribution (a single `rustkey.exe`)

`target\release\rustkey.exe` is self-contained: just copy it to a Windows 10
1809+ (x64) machine and run it, nothing else to install (the IME additionally
needs `rustkey_tsf.dll`, see above):

- The CRT is statically linked (`.cargo\config.toml`), so the VC++
  Redistributable is not required.
- The Windows App Runtime (WinUI 3) is compressed and embedded in the exe
  (`build.rs`). The first time settings is opened, it is extracted (about 1
  second) to `%LOCALAPPDATA%\RustKey\runtime\<id>\` along with a copy of the
  exe, and the settings window runs from there. The tray input method does not
  need this runtime.
- The exe is not code-signed, so Windows SmartScreen may warn on first run.

> Because of UIPI, to type into a window running as Administrator, RustKey must
> also run as Administrator.

## License

GPL-3.0-only.
