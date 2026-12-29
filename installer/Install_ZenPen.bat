@echo off
chcp 65001 >nul
title Cai dat ZenPen betatest003
echo ============================================
echo   ZenPen betatest003 - User Installer
echo   Khong can quyen Admin / Zero Admin needed
echo ============================================
echo.

set "SRC=%~dp0ZenPen.exe"
set "DEST=%LOCALAPPDATA%\ZenPen"
set "CFG=%APPDATA%\ZenPen\config.toml"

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

echo [1/3] Da cai dat tai: "%DEST%\ZenPen.exe"
"%DEST%\ZenPen.exe" --install-shortcuts
echo [2/3] Da tao shortcut tren Desktop va Start Menu!

if not exist "%CFG%" (
    "%DEST%\ZenPen.exe" --reset-config
    echo [3/3] Da khoi tao cau hinh mac dinh toi uu (betatest003)!
) else (
    choice /C YN /N /T 5 /D Y /M "Ap dung cai dat mac dinh toi uu moi (betatest003)? [Y/N, mac dinh Y sau 5s]: "
    if not errorlevel 2 (
        "%DEST%\ZenPen.exe" --reset-config
        echo [3/3] Da ap dung cai dat mac dinh toi uu (betatest003)!
    ) else (
        echo [3/3] Da giu nguyen cau hinh cu cua ban.
    )
)

echo.
echo Dang khoi dong ZenPen...
start "" "%DEST%\ZenPen.exe"
echo Hoan tat! / Done!
timeout /t 2 >nul
