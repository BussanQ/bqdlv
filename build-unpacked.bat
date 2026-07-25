@echo off
setlocal EnableExtensions
chcp 65001 >nul

rem Always run from the repository root.
cd /d "%~dp0"

rem Use domestic mirrors for Electron and electron-builder binaries.
set "ELECTRON_MIRROR=https://npmmirror.com/mirrors/electron/"
set "ELECTRON_BUILDER_BINARIES_MIRROR=https://npmmirror.com/mirrors/electron-builder-binaries/"
set "npm_config_electron_mirror=https://npmmirror.com/mirrors/electron/"
set "npm_config_electron_builder_binaries_mirror=https://npmmirror.com/mirrors/electron-builder-binaries/"

rem Default Windows GNU build toolchain locations. Existing environment values win.
if not defined DLV_RUST_GNU_HOME set "DLV_RUST_GNU_HOME=D:\Dev\program\rust-1.97.0-x86_64-pc-windows-gnu-installed"
if not defined DLV_MSYS2_HOME set "DLV_MSYS2_HOME=D:\Dev\program\msys64"

where pnpm >nul 2>nul
if errorlevel 1 (
  echo [ERROR] pnpm was not found in PATH.
  exit /b 1
)

rem Packaging cannot replace files while the unpacked application is running.
%SystemRoot%\System32\tasklist.exe /FI "IMAGENAME eq DLV.exe" /NH 2>nul | %SystemRoot%\System32\findstr.exe /I /C:"DLV.exe" >nul
if not errorlevel 1 (
  echo [ERROR] DLV.exe is running. Exit DLV from the system tray and retry.
  exit /b 1
)

%SystemRoot%\System32\tasklist.exe /FI "IMAGENAME eq dlv-sidecar.exe" /NH 2>nul | %SystemRoot%\System32\findstr.exe /I /C:"dlv-sidecar.exe" >nul
if not errorlevel 1 (
  echo [ERROR] dlv-sidecar.exe is running. Stop it and retry.
  exit /b 1
)

echo [1/4] Installing dependencies...
call pnpm install --frozen-lockfile
if errorlevel 1 goto :failed

echo [2/4] Building renderer, Electron main process, and Rust sidecar...
call pnpm build
if errorlevel 1 goto :failed

echo [3/4] Creating Windows unpacked release...
call pnpm --filter @dlv/desktop exec electron-builder --win --x64 --dir
if errorlevel 1 goto :failed

echo [4/4] Removing packaging intermediate outputs...
if exist "apps\desktop\dist" rmdir /s /q "apps\desktop\dist"
if exist "apps\desktop\dist-electron" rmdir /s /q "apps\desktop\dist-electron"

rem Keep only release\win-unpacked.
if exist "apps\desktop\release" (
  for %%F in ("apps\desktop\release\*") do (
    if not exist "%%~fF\" del /f /q "%%~fF" >nul 2>nul
  )
  for /d %%D in ("apps\desktop\release\*") do (
    if /I not "%%~nxD"=="win-unpacked" rmdir /s /q "%%~fD"
  )
)

if not exist "apps\desktop\release\win-unpacked\DLV.exe" (
  echo [ERROR] Packaging completed but DLV.exe was not found.
  exit /b 1
)

if not exist "apps\desktop\release\win-unpacked\resources\bin\dlv-sidecar.exe" (
  echo [ERROR] Packaging completed but dlv-sidecar.exe was not found.
  exit /b 1
)

echo.
echo [OK] Windows unpacked release created:
echo      %CD%\apps\desktop\release\win-unpacked\DLV.exe
exit /b 0

:failed
echo.
echo [ERROR] Build failed with exit code %ERRORLEVEL%.
exit /b %ERRORLEVEL%
