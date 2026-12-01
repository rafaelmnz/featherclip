@echo off
rem Test aid: replaces the installed FeatherClip.exe with fc-test\FeatherClip.exe and starts it
rem in the desktop session with its debug log in fc-test\app.log.
taskkill /im FeatherClip.exe /f >nul 2>&1
timeout /t 1 /nobreak >nul
copy /y "%USERPROFILE%\fc-test\FeatherClip.exe" "%LOCALAPPDATA%\Programs\FeatherClip\FeatherClip.exe" >nul
del /q "%USERPROFILE%\fc-test\app.log" 2>nul
set FEATHERCLIP_DEBUG=%USERPROFILE%\fc-test\app.log
start "" "%LOCALAPPDATA%\Programs\FeatherClip\FeatherClip.exe" --background
