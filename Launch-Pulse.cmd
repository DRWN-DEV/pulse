@echo off
setlocal
set "EXE=%~dp0src-tauri\target\debug\pulse.exe"
if exist "%~dp0src-tauri\target\release\pulse.exe" set "EXE=%~dp0src-tauri\target\release\pulse.exe"
if not exist "%EXE%" (
  echo Pulse binary not found. Run Dev-Pulse.cmd or build first.
  pause
  exit /b 1
)
start "" "%EXE%"
