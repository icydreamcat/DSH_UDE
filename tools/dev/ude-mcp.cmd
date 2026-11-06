@echo off
setlocal
set "REPO=%~dp0..\.."
for %%I in ("%REPO%") do set "REPO=%%~fI"
if not defined UDE_WORKSPACE (
  if exist "%REPO%\..\output" (
    for %%I in ("%REPO%\..\output") do set "UDE_WORKSPACE=%%~fI"
  ) else (
    set "UDE_WORKSPACE=%REPO%\output"
  )
)
if not defined FFMPEG_PATH (
  if exist "%UDE_WORKSPACE%\tools\bin\ffmpeg.exe" set "FFMPEG_PATH=%UDE_WORKSPACE%\tools\bin\ffmpeg.exe"
)
if not defined FFMPEG_PATH (
  if exist "%UDE_WORKSPACE%\..\tools\bin\ffmpeg.exe" set "FFMPEG_PATH=%UDE_WORKSPACE%\..\tools\bin\ffmpeg.exe"
)
if not defined FFMPEG_PATH (
  if exist "%REPO%\tools\bin\ffmpeg.exe" set "FFMPEG_PATH=%REPO%\tools\bin\ffmpeg.exe"
)
if not defined UDE_VULKAN_DLL (
  if exist "%UDE_WORKSPACE%\tools\bin\ude_vulkan_3d.dll" set "UDE_VULKAN_DLL=%UDE_WORKSPACE%\tools\bin\ude_vulkan_3d.dll"
)
if not defined UDE_VULKAN_DLL (
  if exist "%UDE_WORKSPACE%\..\tools\bin\ude_vulkan_3d.dll" set "UDE_VULKAN_DLL=%UDE_WORKSPACE%\..\tools\bin\ude_vulkan_3d.dll"
)
set "UDE_BIN=%REPO%\engine\target\release\ude.exe"
if not exist "%UDE_BIN%" set "UDE_BIN=%REPO%\engine\target\debug\ude.exe"
if not exist "%UDE_BIN%" set "UDE_BIN=%UDE_WORKSPACE%\tools\bin\ude.exe"
if not exist "%UDE_BIN%" set "UDE_BIN=%UDE_WORKSPACE%\..\tools\bin\ude.exe"
if not exist "%UDE_BIN%" (
  echo UDE binary not found. Run: cargo build --release -p ude-cli 1>&2
  exit /b 1
)
"%UDE_BIN%" mcp --stdio
exit /b %ERRORLEVEL%
