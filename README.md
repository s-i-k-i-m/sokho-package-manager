<div align="center">

# 📦 SOKHO Package Manager

**A small, modern package manager for Windows — CLI + GUI, built in Rust.**

[![Rust](https://img.shields.io/badge/Rust-2024-ed6b3a?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/platform-Windows-0078d4?logo=windows&logoColor=white)](#)
[![UI](https://img.shields.io/badge/GUI-egui-8957e5)](#-gui)
[![SHA-256](https://img.shields.io/badge/verify-SHA--256-2ea043)](#-security-model)

[English](README.md) · [فارسی](README.fa.md)

</div>

---

`spm` (Sokho Package Manager) installs, lists and removes Windows applications from a
JSON registry or a local manifest. Every package is verified with **SHA-256**, installed
into a per-user or machine-wide prefix, and exposed through a **shim** on `PATH` — so no
installer dialogs, no registry pollution, and clean uninstalls.

## ✨ Features

| | Feature |
|---|---|
| 🔎 | `search` — query the package registry |
| ⬇️ | `install` — from registry or a local manifest (`--local`) |
| 🗑️ | `uninstall` — removes files, shim and state |
| 📋 | `list` — installed packages, scope and shim path |
| 🔐 | SHA-256 checksum verification before install |
| 👤 | Two scopes: `user` (`%LOCALAPPDATA%`) and `machine` (Program Files) |
| 🖼️ | Native GUI built with `egui`/`eframe` |
| 🧱 | Workspace: `sokho-core` (engine) · `sokho-cli` · `sokho-gui` |

## 🚀 Build

```bash
cargo build --release
```

Binaries:

```
target/release/sokho.exe        # CLI
target/release/sokho-gui.exe    # GUI
```

## 🖥 CLI

```bash
sokho search firefox
sokho install firefox
sokho install ./manifests/mytool.json --local
sokho list
sokho uninstall firefox
sokho --scope machine install mytool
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

- The archive is downloaded, **hashed**, and compared to the manifest before anything is
  extracted.
- `allowed_scopes` limits whether a package may be installed system-wide.
- State lives in a JSON file per scope; the shim is a tiny launcher on `PATH`.
- No elevation unless you explicitly choose `--scope machine`.

## 🗂 Project layout

```
sokho-package-manager/
├── Cargo.toml          # workspace
├── sokho-core/         # engine: registry, manifests, install/uninstall, state
├── sokho-cli/          # clap-based command line
└── sokho-gui/          # egui desktop app
```

## 🗺 Roadmap

- [ ] Remote registry index (HTTP + signature)
- [ ] `update` / `upgrade` commands
- [ ] Parallel downloads with progress bars
- [ ] Winget/Chocolatey import
- [ ] Signed manifests (minisign/ed25519)

## 📄 License

No license file yet — add one before publishing.
