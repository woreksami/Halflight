@echo off
rem Same start as PLAY_FRAMEGEN.cmd, with the diagnostics build recording 3 frames
rem at 4 and at 7 minutes after the start (GPU timestamps of every submission).
rem The reports land in %LOCALAPPDATA%\victory\logs\timeline.*.json and .txt.
setlocal
set "VICTORY_BUILD=diag"
set "VICTORY_TIMELINE=240+420,3,%LOCALAPPDATA%\victory\logs\timeline.json"
call "%~dp0PLAY_FRAMEGEN.cmd" %*
