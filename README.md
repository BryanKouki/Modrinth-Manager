# Modrinth Manager

Formerly Modrinth Collection Downloader.

Download whole [Modrinth](https://modrinth.com) collections, find out why a
game does not start and fix it in a click, and install modpacks. Works with
Prism Launcher or any game folder. Written in Rust. Made by
[BryanKouki](https://github.com/BryanKouki).

## Download

From the Releases page:

- `ModrinthManager-3.1.1-windows-x64.exe`: desktop app, opens full window.
  Needs the Microsoft Edge WebView2 runtime, included in Windows 11 and
  updated Windows 10.
- `mrm-3.1.1-windows-x64.exe`: command line.

The executables are not code-signed, so Windows SmartScreen may warn on first run.

## Collections

Paste a collection ID or URL, optionally load and uncheck items, choose the
Minecraft version, loader, format (folder, `.zip` or `.mrpack`) and folder,
then download. **Check availability** shows, without downloading, which items
already have a version for that Minecraft version and loader.

**Find newest version** shows the newest Minecraft release that every selected
item has a version for (with the chosen loader), and how many items each newer
release is still missing. Choose whether item versions count when they are
release, beta or alpha (any, by default), or only release or beta. Set
**Allow missing** to find the newest release that is missing at most that many
items. The newest release with the fewest missing items is named and marked in
the list, so you can see how far you can update and what you would lose. Click
a version to use it for the download.

- Folders: `mods`, `resourcepacks`, `shaderpacks`, `plugins`, `datapacks`.
- Stable releases are preferred unless you turn that off.
- Required dependencies are downloaded even if excluded or filtered out.
- `.mrpack` supports Fabric, Forge, NeoForge and Quilt only; plugins and
  datapacks are left out.

## Fix my game

Pick a Prism instance (listed automatically) or any game folder, then Check.
Before you play, it lists what will stop the game from starting:

- a required mod that is missing, disabled, or installed in the wrong version;
- mods made for another loader, Minecraft, NeoForge or Fabric Loader version;
- the same mod installed twice, and damaged jars;
- mods that declare they do not work together, with the author's reason when given.

Each problem comes with fix buttons:

- **Install**: finds the missing mod on Modrinth for this Minecraft and
  loader, with the mods it requires. The downloaded jar must declare the
  missing mod ID, or it is removed again.
- **Update**: replaces a mod with its newest version for this game.
- **Enable / Disable**: renames `x.jar` to `x.jar.disabled` and back, the same
  way Prism turns mods off.

**Fix all** applies every fix that needs no choice. When a problem has two
options (for example, two mods that do not work together), you pick one.

If the game already crashed, it reads the newest crash report,
`logs/latest.log` or Java's `hs_err_pid*.log`, says in plain words what
happened, names the likely mods (with Update and Disable buttons) and shows
the key lines. **Copy report** puts it all on the clipboard.

The Minecraft and loader versions come from the last launch log, Prism's
`mmc-pack.json` or the pack's `modrinth.index.json`; you can correct them
before fixing. The check reads Fabric, Quilt, NeoForge and Forge mods,
including mods bundled inside other jars. It only reports what it is sure
about, so an empty list is not a guarantee: a mod can still crash at runtime.

## Modpacks

Search Modrinth (optionally by Minecraft version and loader), pick a modpack
and a version, choose where to install, and install. A `.mrpack` file you
already have works too (From file).

- Installed into Prism Launcher's instances folder (usually
  `%APPDATA%\PrismLauncher\instances`, chosen by default when found), the pack
  becomes a new Prism instance with the right Minecraft and loader. Restart
  Prism if it is open and the instance does not show up.
- Anywhere else it becomes a ready-to-use game folder, and the result tells
  you which Minecraft and loader version it needs.

Every file is checked against the SHA-512 checksum in the pack. Only files
hosted on Modrinth's CDN are downloaded; any other file is listed as not
downloaded. Server-only files are left out. The pack's settings and extras
(`overrides`) are copied, and entries that would land outside the new folder
are refused.

## Command line

```bash
mrm -c N6yU1DBr -v 1.21.1 -l neoforge -d ./output --zip -y
```

```bash
mrm --doctor "C:\path\to\instance"
```

```bash
mrm --pack fabulously-optimized -v 1.21.1 -d "C:\Games"
```

`--pack` takes a slug, a modrinth.com link or a `.mrpack` file. Run
`mrm --help` for every option.

## Rules

- Nothing is ever overwritten: ` (2)`, ` (3)` are appended to new names.
- Nothing is deleted: an updated jar is moved to `mods-backup` next to the
  `mods` folder.
- Nothing changes in a game folder until you click a fix.

## Build

Needs a stable Rust toolchain (and, on Windows, the MSVC build tools).

```bash
cargo test --release
```

```bash
cargo test --release -- --ignored
```

```bash
cargo build --release
```

The ignored test uses the real Modrinth API. Only Windows x64 has been built
and tested.

## Security and privacy

Network access is limited to `api.modrinth.com` and `cdn.modrinth.com`. While
saving a collection as `.mrpack`, the chosen loader's official metadata
service is also contacted (`meta.fabricmc.net`, `meta.quiltmc.org`,
`files.minecraftforge.net` or `maven.neoforged.net`). No telemetry, no
auto-update, nothing downloaded is executed. Checking a game only reads local
files; only its fix buttons go online.

## License

Personal, utility, open-source project. Use, modify and redistribute freely.
