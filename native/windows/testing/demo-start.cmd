@echo off
rem Test aid: starts FeatherClip on a fresh demo history (for screenshots).
set FEATHERCLIP_DATA_DIR=%USERPROFILE%\fc-test\demo
set FEATHERCLIP_DEBUG=%USERPROFILE%\fc-test\demo.log
echo started %date% %time% > "%USERPROFILE%\fc-test\demo-start.txt"
"%LOCALAPPDATA%\Programs\FeatherClip\FeatherClip.exe" --background
echo exit %errorlevel% >> "%USERPROFILE%\fc-test\demo-start.txt"
