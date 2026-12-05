<div align=right>
  <a href="README.md">English</a>
</div>
<div align="center">

# `📦 PCK0 Workbench / pcktool`
> 打开、浏览和重新打包 PCK0 `.package` 资源包。主要为《九阴真经》打造。

</div>

> [!NOTE]
> 本文译自英文版 [README](README.md)，如有出入，以英文版为准。文中链接的其他文档只有英文版。

<p align="center">
  <img src="docs/images/workbench.zh-CN.png" alt="打开了 lua64.package 的 PCK0 Workbench" width="720">
</p>

## 下载

| | 桌面应用 | 命令行工具 |
|---|---|---|
| Windows | [安装包](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pck0-workbench-windows-x86_64-setup.exe) · [便携版 ZIP](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pck0-workbench-windows-x86_64-portable.zip) | [ZIP](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pcktool-windows-x86_64.zip) |
| Linux | [AppImage](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pck0-workbench-linux-x86_64.AppImage) | [ZIP](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pcktool-linux-x86_64.zip) |
| macOS | [Apple 芯片](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pck0-workbench-macos-aarch64.dmg) · [Intel](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pck0-workbench-macos-x86_64.dmg) | [Apple 芯片](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pcktool-macos-aarch64.zip) · [Intel](https://github.com/Neotamandua/pck0_packer/releases/latest/download/pcktool-macos-x86_64.zip) |

旧版本在[发布页面](https://github.com/Neotamandua/pck0_packer/releases)。

## 桌面应用

PCK0 Workbench 是一个小巧的桌面应用。把资源包拖进窗口，就可以：

- 像资源管理器一样按文件夹浏览
- 直接预览文本、Lua 字符串和十六进制内容
- 一键测试包里的所有文件
- 解压全部文件、某个文件夹或单个文件
- 解压时顺便解码游戏的 Lua 脚本
- 把改好的文件夹重新打包，或者新建资源包

支持中文和英文。

## 命令行工具

`pcktool` 可以列出包里的文件，也能解压、打包、重新打包和校验资源包，适合写脚本和批量处理。

```bash
pcktool list archive.package
pcktool extract archive.package ./out
pcktool repack archive.package ./out ./rebuilt.package
pcktool verify ./rebuilt.package
```

运行 `pcktool --help` 或 `pcktool <命令> --help` 可以查看全部选项。几个常用的：

- `--profile 9yin` 会把补丁文件放到对应资源包的目录下。再加上 `--analysis-dir ./decoded` 和 `--assets-root <游戏目录>`，还能另存解码后的 Lua 脚本。详见[格式配置](docs/profiles/README.md)。
- `extract --batch` 也会搜索子文件夹，默认查找 `.package` 和 `.patch` 文件。
- `pack --deterministic` 使用固定时间戳，重复打包的结果会一致。
- `--encoding` 指定文件名编码，默认是 GBK。

## 从源码构建

需要 stable 版 Rust 工具链。

```bash
cargo build --release --locked
```

生成的程序在 `target/release` 目录下，Windows 版叫 `pcktool.exe`。想直接用仓库里的格式配置，加上 `--profile-dir docs/profiles`。桌面应用还需要 Node.js、pnpm 和 Tauri 的系统依赖。

```bash
cd apps/gui
pnpm install
pnpm tauri dev
```

`pnpm tauri build` 会生成安装包。开发说明和验收测试见 [apps/gui/README.md](apps/gui/README.md)。

## 解压安全

包里的路径一律不信任。解压时会拦下用 `..` 跳到上级目录的路径、绝对路径和 Windows 保留设备名等。文件先写入临时文件，zlib 和大小校验都通过后才移到目标位置。

## 需要知道的

- 重新打包以修改后的文件夹为准。路径与原包一致的文件会保留时间戳和补丁目标。新旧资源包的字节仍可能不同。
- 不支持创建补丁目标或应用补丁。
- 每个文件的大小和偏移量都必须小于 4 GiB。

格式细节见 [docs/FORMAT.md](docs/FORMAT.md) 和 [docs/RESOURCE_FORMATS.md](docs/RESOURCE_FORMATS.md)。

## 许可证

[Mozilla Public License 2.0](LICENSE)
