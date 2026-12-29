@echo off
chcp 65001 >nul
title Go cai dat ZenPen
echo ============================================
echo   Go cai dat ZenPen / Uninstall ZenPen
echo ============================================
echo.

taskkill /IM ZenPen.exe /F >nul 2>&1
timeout /t 1 /nobreak >nul

if exist "%USERPROFILE%\Desktop\ZenPen.lnk" del /F /Q "%USERPROFILE%\Desktop\ZenPen.lnk"
if exist "%APPDATA%\Microsoft\Windows\Start Menu\Programs\ZenPen.lnk" del /F /Q "%APPDATA%\Microsoft\Windows\Start Menu\Programs\ZenPen.lnk"
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v "ZenPen" /f >nul 2>&1

if exist "%LOCALAPPDATA%\ZenPen" rmdir /S /Q "%LOCALAPPDATA%\ZenPen"

echo Da go sach ZenPen va shortcut!
echo (File cau hinh ca nhan duoc giu tai %APPDATA%\ZenPen\config.toml)
echo.
pause
