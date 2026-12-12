<div align="center">

# 📦 پکیج‌منیجر سوخو (`spm`)

**یک پکیج‌منیجر کوچک، سریع و کم‌حجم برای ویندوز — خط فرمان (CLI) و رابط گرافیکی بومی Win32، نوشته‌شده با Rust.**

[![Rust](https://img.shields.io/badge/Rust-2021-ed6b3a?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/platform-Windows-0078d4?logo=windows&logoColor=white)](#)
[![UI](https://img.shields.io/badge/GUI-Native%20Win32-2ea043)](#-ساختار-پروژه)

[English](README.md) · [فارسی](README.fa.md)

</div>

---

`spm` (SOKHO Package Manager) ابزارها و برنامه‌های ویندوز را در همه منابع جستجو کرده و به شکل تمیز نصب، فهرست و حذف می‌کند.
هر دو فایل اجرایی (`spm.exe` و `sokho-gui.exe`) با حجم حدود ۵۲۰ کیلوبایت و بدون وابستگی‌های سنگین ساخته می‌شوند.

## ✨ امکانات

| | امکان |
|---|---|
| 🔎 | **جستجوی همه‌جانبه و موازی**: رجیستری SPM، Winget، Microsoft Store، مخازن Scoop، GitHub Releases، Chocolatey، برنامه‌های نصب‌شده ویندوز، `PATH` و منوی استارت |
| ⬇️ | **نصب هر چیزی**: `spm install <نام\|شناسه\|لینک\|فایل>` — پشتیبانی از `.exe`، `.msi`، `.msix`/`.appx`، `.msu`، `.zip`، `.7z`، `.tar.*`، پوشه، `scoop:...`، `github:owner/repo`، `msstore:...` و مانیفست محلی (`--local`) |
| 🗑️ | `uninstall` — حذف فایل‌ها، شیم، وضعیت و اجرای حذف‌کننده سیستمی (MSI/Winget/نصاب‌های ثبت‌شده) |
| 📋 | `list` / `path` / `clean` / `self-install` با پشتیبانی کامل `--json` |
| 🔐 | بررسی جریانی checksum SHA-256 و محافظت از مسیرهای ناامن در ZIP |
| 👤 | دو محدوده نصب: `user` (`%LOCALAPPDATA%\Sokho`) و `machine` (`%ProgramData%\Sokho`) |
| 🖼️ | رابط گرافیکی بومی Win32 (`sokho-gui.exe`) با اجرای غیرهمگام در پس‌زمینه و پشتیبانی کامل فارسی |
| 🧱 | ورک‌اسپیس: `sokho-core` (موتور) · `sokho-cli` (`spm`) · `sokho-gui` |

## 🚀 ساخت و نصب

```cmd
install-sokho.cmd
```

یا ساخت دستی:

```bash
cargo build --release
```

خروجی‌ها:

```
target/release/spm.exe          # خط فرمان (~528 KB)
target/release/sokho-gui.exe    # رابط گرافیکی Win32 (~520 KB)
```

## 🖥 خط فرمان

```bash
spm search fd                           # جستجو در همه منابع به‌صورت هم‌زمان
spm search notepad --offline            # جستجو فقط در منابع محلی و آفلاین
spm search vlc --source winget,github   # فیلتر کردن منابع جستجو
spm install 7zip                        # نصب از رجیستری
spm install scoop:Main/fd               # نصب مستقیم از مخزن Scoop
spm install github:ip7z/7zip            # نصب آخرین نسخه ویندوزی از GitHub
spm install https://example.com/app.zip # نصب مستقیم از لینک یا فایل محلی
spm install ./manifests/mytool.json --local
spm list
spm uninstall fd
spm --scope machine install git
spm path --add
spm clean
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

- فایل‌ها پیش از استخراج یا اجرا به‌صورت جریانی **SHA-256** می‌شوند و با مقدار مانیفست تطبیق داده می‌شوند.
- استخراج ZIP به‌صورت جریانی انجام شده و مسیرهای ناامن (`..`) مسدود می‌شوند.
- نصب جدید در پوشه موقت استیج می‌شود تا در صورت خطا، نسخه قبلی خراب نشود.
- `allowed_scopes` مشخص می‌کند بسته اجازه نصب سیستمی دارد یا نه.
- بدون درخواست دسترسی مدیر، مگر برای دستورات تغییردهنده در `--scope machine`.

## 🗂 ساختار پروژه

```
sokho-package-manager/
├── Cargo.toml          # ورک‌اسپیس و پروفایل‌های بهینه حجم
├── install-sokho.cmd   # اسکریپت ساخت و نصب روی ویندوز
├── sokho-core/         # موتور: جستجوی چندمنبعی، ZIP/SHA-256 جریانی، Win32 PATH/رجیستری، تست‌ها
├── sokho-cli/          # خط فرمان بدون وابستگی اضافه (spm.exe)
└── sokho-gui/          # برنامه دسکتاپ بومی Win32 (sokho-gui.exe)
```

## 📄 مجوز

هنوز فایل مجوز ندارد — قبل از انتشار یکی اضافه کن.
