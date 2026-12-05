<div align=right>
  <a href="README.中文.md">中文</a>
</div>
<div align="center">

# `📦 PCK0 Workbench / pcktool`
> Open, browse and rebuild PCK0 `.package` archives. Built with Age of Wushu (九阴真经) in mind.

</div>

<p align="center">
  <img src="docs/images/workbench.png" alt="PCK0 Workbench with lua64.package open" width="720">
</p>

## Download

| | App | Command line |
|---|---|---|
| Windows | [Installer](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pck0-workbench-windows-x86_64-setup.exe) · [Portable ZIP](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pck0-workbench-windows-x86_64-portable.zip) | [ZIP](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pcktool-windows-x86_64.zip) |
| Linux | [AppImage](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pck0-workbench-linux-x86_64.AppImage) | [ZIP](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pcktool-linux-x86_64.zip) |
| macOS | [Apple Silicon](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pck0-workbench-macos-aarch64.dmg) · [Intel](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pck0-workbench-macos-x86_64.dmg) | [Apple Silicon](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pcktool-macos-aarch64.zip) · [Intel](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pcktool-macos-x86_64.zip) |

Older versions are on the [releases page](https://github.com/Neotamandua/pck0_packer/releases).

## The app

PCK0 Workbench is a small desktop app. Drop an archive on the window and you can:

- browse it folder by folder, like in Explorer
- preview text, Lua strings and hex right away
- test every file in the archive with one click
- extract everything, one folder or a single file
- decode the game's Lua scripts while extracting
- repack an edited folder or build a new archive

Supports English and Chinese (简体中文).

## The command line tool

`pcktool` lists the files in an archive. It can also extract, pack, repack and verify archives. Handy for scripts and batch runs.

```bash
pcktool list archive.package
pcktool extract archive.package ./out
pcktool repack archive.package ./out ./rebuilt.package
pcktool verify ./rebuilt.package
```

Run `pcktool --help` or `pcktool <command> --help` to see every option. A few worth knowing:

- `--profile 9yin` sorts patch files under their target package. Add `--analysis-dir ./decoded` and `--assets-root <game folder>` to also save decoded Lua scripts. See [profiles](docs/profiles/README.md).
- `extract --batch` searches subfolders too, looking for `.package` and `.patch` files by default.
- `pack --deterministic` uses a fixed timestamp, so repeat builds match.
- `--encoding` picks the filename encoding. The default is GBK.

## Build from source

You need a stable Rust toolchain.

```bash
cargo build --release --locked
```

That gives you `pcktool` (`pcktool.exe` on Windows) in `target/release`. Add `--profile-dir docs/profiles` to use the profiles straight from the repo. For the app you also need Node.js, pnpm and the Tauri prerequisites.

```bash
cd apps/gui
pnpm install
pnpm tauri dev
```

`pnpm tauri build` makes the installer. Dev notes and acceptance tests are in [apps/gui/README.md](apps/gui/README.md).

## Safe by default

Paths inside an archive are never trusted. Extraction blocks `..`, absolute paths, Windows device names and similar tricks. Files go to a temp file first and only move into place once the zlib and size checks pass.

## Good to know

- A repack uses your edited folder. Files at matching paths keep their timestamps and patch targets. The bytes can still differ from the original.
- Creating patch targets or applying patches isn't supported.
- Each file and its offset must stay under 4 GiB.

Format details are in [docs/FORMAT.md](docs/FORMAT.md) and [docs/RESOURCE_FORMATS.md](docs/RESOURCE_FORMATS.md).

## License

[Mozilla Public License 2.0](LICENSE)
