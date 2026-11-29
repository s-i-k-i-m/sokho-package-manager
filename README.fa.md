<div align="center">

# 📦 پکیج‌منیجر سوخو

**یک پکیج‌منیجر کوچک و مدرن برای ویندوز — CLI و GUI، نوشته‌شده با Rust.**

[![Rust](https://img.shields.io/badge/Rust-2024-ed6b3a?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/platform-Windows-0078d4?logo=windows&logoColor=white)](#)
[![UI](https://img.shields.io/badge/GUI-egui-8957e5)](#-رابط-گرافیکی)

[English](README.md) · [فارسی](README.fa.md)

</div>

---

`spm` برنامه‌های ویندوز را از یک رجیستری JSON یا مانیفست محلی نصب، فهرست و حذف می‌کند.
هر بسته با **SHA-256** بررسی می‌شود، در مسیر کاربر یا کل ماشین نصب می‌شود و از طریق یک
**شیم** روی `PATH` در دسترس قرار می‌گیرد — بدون پنجرهٔ نصب، بدون آلودگی رجیستری و با
حذف تمیز.

## ✨ امکانات

| | امکان |
|---|---|
| 🔎 | `search` — جستجو در رجیستری بسته‌ها |
| ⬇️ | `install` — از رجیستری یا مانیفست محلی (`--local`) |
| 🗑️ | `uninstall` — حذف فایل‌ها، شیم و وضعیت |
| 📋 | `list` — بسته‌های نصب‌شده، اسکوپ و مسیر شیم |
| 🔐 | بررسی checksum SHA-256 قبل از نصب |
| 👤 | دو اسکوپ: `user` (`%LOCALAPPDATA%`) و `machine` (Program Files) |
| 🖼️ | رابط گرافیکی بومی با `egui`/`eframe` |
| 🧱 | ورک‌اسپیس: `sokho-core` (موتور) · `sokho-cli` · `sokho-gui` |

## 🚀 ساخت

```bash
cargo build --release
```

خروجی:

```
target/release/sokho.exe        # CLI
target/release/sokho-gui.exe    # GUI
```

## 🖥 خط فرمان

```bash
sokho search firefox
sokho install firefox
sokho install ./manifests/mytool.json --local
sokho list
sokho uninstall firefox
sokho --scope machine install mytool
```

## 🧾 قالب مانیفست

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

## 🔐 مدل امنیتی

- آرشیو دانلود می‌شود، **هش** گرفته می‌شود و قبل از استخراج با مانیفست مقایسه می‌شود.
- `allowed_scopes` تعیین می‌کند بسته اجازهٔ نصب سیستمی دارد یا نه.
- وضعیت در یک فایل JSON برای هر اسکوپ نگه‌داری می‌شود؛ شیم یک لانچر کوچک روی `PATH` است.
- بدون دسترسی ادمین، مگر اینکه خودت `--scope machine` را انتخاب کنی.

## 🗂 ساختار پروژه

```
sokho-package-manager/
├── Cargo.toml          # ورک‌اسپیس
├── sokho-core/         # موتور: رجیستری، مانیفست، نصب/حذف، وضعیت
├── sokho-cli/          # خط فرمان با clap
└── sokho-gui/          # اپ دسکتاپ egui
```

## 🗺 نقشهٔ راه

- [ ] ایندکس رجیستری راه‌دور (HTTP + امضا)
- [ ] دستورات `update` / `upgrade`
- [ ] دانلود موازی با نوار پیشرفت
- [ ] ایمپورت از Winget/Chocolatey
- [ ] مانیفست‌های امضاشده (minisign/ed25519)

## 📄 مجوز

هنوز فایل مجوز ندارد — قبل از انتشار یکی اضافه کن.
