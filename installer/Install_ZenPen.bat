@echo off
chcp 65001 >nul
title Cai dat ZenPen betatest002
echo ============================================
echo   ZenPen betatest002 - User Installer
echo   Khong can quyen Admin / Zero Admin needed
echo ============================================
echo.

set "SRC=%~dp0ZenPen.exe"
set "DEST=%LOCALAPPDATA%\ZenPen"

if not exist "%SRC%" (
    echo [LOI] Khong tim thay ZenPen.exe cung thu muc!
    echo [ERR] ZenPen.exe not found next to this script!
    pause
    exit /b 1
)

taskkill /IM ZenPen.exe /F >nul 2>&1
timeout /t 1 /nobreak >nul

if not exist "%DEST%" mkdir "%DEST%"
copy /Y "%SRC%" "%DEST%\ZenPen.exe" >nul
if errorlevel 1 (
    echo [LOI] Khong the sao chep ZenPen.exe vao "%DEST%"
    pause
    exit /b 1
)

echo [1/2] Da cai dat tai: "%DEST%\ZenPen.exe"
"%DEST%\ZenPen.exe" --install-shortcuts
echo [2/2] Da tao shortcut tren Desktop va Start Menu!
echo.
echo Dang khoi dong ZenPen...
start "" "%DEST%\ZenPen.exe"
echo Hoan tat! / Done!
timeout /t 2 >nul
