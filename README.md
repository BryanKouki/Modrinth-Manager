# Modrinth Collection Downloader

Download every mod, resource pack, shader, plugin and datapack of a public
[Modrinth](https://modrinth.com) collection into sorted folders, a `.zip` or a
`.mrpack`. Written in Rust. Made by [BryanKouki](https://github.com/BryanKouki).

![Main window](docs/app-screenshot.png)

## Download

From the Releases page:

- `ModrinthCollectionDownloader-2.0.0-windows-x64.exe`: desktop app. Needs the
  Microsoft Edge WebView2 runtime, included in Windows 11 and updated Windows 10.
- `mcd-2.0.0-windows-x64.exe`: command line.

The executables are not code-signed, so Windows SmartScreen may warn on first run.

## Use

Paste a collection ID or URL, optionally load and uncheck items, choose the
Minecraft version, loader, format and folder, then download.

Command line:

```bash
mcd -c N6yU1DBr -v 1.21.1 -l neoforge -d ./output --zip -y
```

Run `mcd --help` for every option.

## Rules

- Folders: `mods`, `resourcepacks`, `shaderpacks`, `plugins`, `datapacks`.
- Stable releases are preferred unless you turn that off.
- Required dependencies are downloaded even if excluded or filtered out.
- Existing files are never overwritten: ` (2)`, ` (3)` are appended.
- `.mrpack` supports Fabric, Forge, NeoForge and Quilt only; plugins and
  datapacks are left out. Resource packs and shaders are included.

## What changed since 1.0

- Rewritten in Rust with a new interface; much smaller executable.
- Batched project lookups, server-side version filtering, parallel downloads.
- Every download is checked against Modrinth's SHA-512.
- File names from the network can no longer leave the target folder.
- Retries on rate limits and network errors; cancel stops mid-file.
- `.mrpack`: no more wrong NeoForge version when none matches, no beta Quilt
  loader, no invalid `env` values.
- The Python and shell script editions were replaced by `mcd`. They remain in 1.0.

## Build

Needs a stable Rust toolchain (and, on Windows, the MSVC build tools).

```bash
cargo test --release
```

```bash
cargo build --release
```

Only Windows x64 has been built and tested.

## Security and privacy

Network access is limited to `api.modrinth.com` and `cdn.modrinth.com`. While
exporting a `.mrpack`, the chosen loader's official metadata service is also
contacted (`meta.fabricmc.net`, `meta.quiltmc.org`, `files.minecraftforge.net`
or `maven.neoforged.net`). No telemetry, no auto-update, nothing downloaded is
executed.

## License

Personal, utility, open-source project. Use, modify and redistribute freely.
