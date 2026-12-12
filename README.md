<div align="center">

# 📦 SOKHO Package Manager (`spm`)

**A tiny, fast Windows package manager — CLI + native Win32 GUI, built in Rust.**

[![Rust](https://img.shields.io/badge/Rust-2021-ed6b3a?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/platform-Windows-0078d4?logo=windows&logoColor=white)](#)
[![UI](https://img.shields.io/badge/GUI-Native%20Win32-2ea043)](#-project-layout)
[![SHA-256](https://img.shields.io/badge/verify-SHA--256-2ea043)](#-security-model)

[English](README.md) · [فارسی](README.fa.md)

</div>

---

`spm` (SOKHO Package Manager) searches everywhere and installs, lists, and removes Windows programs cleanly.
Both binaries (`spm.exe` and `sokho-gui.exe`) compile to ~520 KB each with zero GUI/CLI framework bloat.

## ✨ Features

| | Feature |
|---|---|
| 🔎 | **Search everywhere** in parallel: SPM Registry, Winget, Microsoft Store, Scoop buckets, GitHub Releases, Chocolatey, installed apps, `PATH`, and Start Menu |
| ⬇️ | **Install anything**: `spm install <name\|id\|url\|file>` — supports `.exe`, `.msi`, `.msix`/`.appx`, `.msu`, `.zip`, `.7z`, `.tar.*`, directories, `scoop:...`, `github:owner/repo`, `msstore:...`, and local JSON manifests (`--local`) |
| 🗑️ | `uninstall` — removes files, shims, state, and triggers MSI/Winget/captured Windows uninstallers |
| 📋 | `list` / `path` / `clean` / `self-install` with full `--json` support |
| 🔐 | Streaming SHA-256 checksum verification & ZIP slip protection |
| 👤 | Two scopes: `user` (`%LOCALAPPDATA%\Sokho`) and `machine` (`%ProgramData%\Sokho`) |
| 🖼️ | Lightweight native Win32 GUI (`sokho-gui.exe`) with async background jobs and Persian text support |
| 🧱 | Workspace: `sokho-core` (engine) · `sokho-cli` (`spm`) · `sokho-gui` |

## 🚀 Build & Setup

```cmd
install-sokho.cmd
```

Or build manually:

```bash
cargo build --release
```

Binaries:

```
target/release/spm.exe          # CLI (~528 KB)
target/release/sokho-gui.exe    # Native Win32 GUI (~520 KB)
```

## 🖥 CLI

```bash
spm search fd                           # search everywhere in parallel
spm search notepad --offline            # search only local/offline sources
spm search vlc --source winget,github   # filter search sources
spm install 7zip                        # install from registry
spm install scoop:Main/fd               # install directly from Scoop bucket
spm install github:ip7z/7zip            # install latest Windows release from GitHub
spm install https://example.com/app.zip # install any URL or local archive/installer
spm install ./manifests/mytool.json --local
spm list
spm uninstall fd
spm --scope machine install git
spm path --add
spm clean
```

## 🧾 Manifest format

```json
{
  "id": "mytool",
  "name": "My Tool",
  "version": "1.2.0",
  "source_url_or_path": "https://example.com/mytool.zip",
  "executable": "mytool.exe",
  "sha256": "<64 hex chars>",
  "allowed_scopes": ["User", "Machine"]
}
```

## 🔐 Security model

- Downloaded files are **stream-hashed** with SHA-256 and verified before extraction or execution.
- ZIP extraction streams entries with strict path-traversal protection.
- Installs are staged atomically so a failed upgrade preserves the previous working version.
- `allowed_scopes` limits whether a package may be installed system-wide.
- No elevation unless you explicitly choose `--scope machine` for a mutating command.

## 🗂 Project layout

```
sokho-package-manager/
├── Cargo.toml          # workspace & size-optimized release/dev profiles
├── install-sokho.cmd   # Windows build + self-install helper
├── sokho-core/         # engine: multi-source search, streaming ZIP/SHA-256, Win32 PATH/registry, tests
├── sokho-cli/          # zero-dep CLI (spm.exe)
└── sokho-gui/          # native Win32 desktop app (sokho-gui.exe)
```

## 📄 License

No license file yet — add one before publishing.
