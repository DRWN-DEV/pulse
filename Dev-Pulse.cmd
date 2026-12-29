@echo off
setlocal
if exist "%USERPROFILE%\.msvc\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64" (
  set "PATH=%USERPROFILE%\.msvc\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64;%USERPROFILE%\.msvc\WindowsKits\Windows Kits\10\bin\10.0.26100.0\x64;%PATH%"
)
if exist "%USERPROFILE%\.cargo\bin" (
  set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
)
cd /d "%~dp0"
npm.cmd run tauri dev
