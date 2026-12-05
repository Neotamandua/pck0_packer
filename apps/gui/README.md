# PCK0 Workbench desktop app

This directory contains the Tauri 2 desktop GUI.

## Using the app

Open an archive or drop it on the window. Everything else is in the toolbar
and menus.

A bundled profile like 9yin turns on by itself when its game executable sits up
to four folders above the archive. Pick another one under **View**. See the
[profile reference](../../docs/profiles/README.md).

## Development

Install the platform prerequisites for Tauri plus Node.js, pnpm, and stable
Rust, then run:

```bash
pnpm install --frozen-lockfile
pnpm check
pnpm test
pnpm tauri dev
```

UI text lives in `src/i18n/en.ts` and `zh-CN.ts`. A test checks that both have
the same keys and placeholders. Errors from the archive library stay in English.

Create an unpackaged native executable with:

```bash
pnpm tauri build --no-bundle
```

Use `pnpm tauri build` for configured installers. Release automation currently
targets Windows NSIS, Linux AppImage, and macOS DMG artifacts on both Intel and
Apple Silicon. Windows also gets `pck0-workbench-windows-x86_64-portable.zip`:
the app as `PCK0 Workbench.exe` with `docs/profiles` beside it. It reads profiles
from its own folder, so it runs from anywhere. It needs the Microsoft Edge WebView2
Runtime, which Windows 11 includes and the installer adds when it is missing.

## Installed profile acceptance test (Windows)

Build the CLI with `cargo build --bin pcktool` from the repository root.
Build a debug installer with `pnpm tauri build --debug --bundles nsis` in
this directory. Use a disposable per-user installation and put the matching
`pcktool.exe` next to the installed `pcktool-gui.exe`. Run the following with
Node.js 22 or newer and the Windows WebView2 Runtime installed.

```powershell
node tests/installed-profile.mjs "C:\path\to\test-install\pcktool-gui.exe"
```

The test creates synthetic encrypted archives, edits a temporary installed
profile while the same GUI is running, and checks both applications against
both revisions. It also checks recursive GUI extraction with one invalid
archive. The printed evidence directory contains JSON results, fixture
profiles, and extracted files. The temporary installed profile is removed.
