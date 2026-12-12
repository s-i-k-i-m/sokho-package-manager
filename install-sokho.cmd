@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0"

echo === SPM (SOKHO Package Manager) - setup ===

where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust و cargo لازم است. از https://rustup.rs نصب کن.
  exit /b 1
)

echo [1/3] ساخت نسخه release ...
cargo build --release
if errorlevel 1 (
  echo ساخت ناموفق بود.
  exit /b 1
)

echo [2/3] نصب spm.exe ...
"%~dp0target\release\spm.exe" self-install --add-path
if errorlevel 1 (
  echo نصب ناموفق بود.
  exit /b 1
)

if defined SOKHO_ROOT (
  set "BIN=%SOKHO_ROOT%\bin"
) else (
  set "BIN=%LOCALAPPDATA%\Sokho\bin"
)

echo [3/3] کپی رابط گرافیکی ...
if exist "%~dp0target\release\sokho-gui.exe" (
  copy /y "%~dp0target\release\sokho-gui.exe" "%BIN%\sokho-gui.exe" >nul
  if errorlevel 1 (
    echo کپی sokho-gui.exe ناموفق بود.
    exit /b 1
  )
)

echo.
echo نصب کامل شد.
echo spm.exe        : %BIN%\spm.exe
echo sokho-gui.exe  : %BIN%\sokho-gui.exe
echo یک ترمینال جدید باز کن و اجرا کن:
echo   spm search 7zip
echo   sudo spm install git --scope machine
endlocal
