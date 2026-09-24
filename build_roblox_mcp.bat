@echo off
setlocal enabledelayedexpansion
title Building Roblox MCP Manager
cd /d "%~dp0"

echo ========================================================
echo        Roblox Studio MCP Manager - Software Build
echo ========================================================
echo.

:: 1. Check Python installation
where python >nul 2>&1
if %errorlevel% neq 0 (
    echo [ERROR] Python is not installed or not found in system PATH.
    echo Please install Python and ensure "Add Python to PATH" is checked.
    echo.
    pause
    exit /b 1
)

:: 2. Check and install PyInstaller if needed
python -m PyInstaller --version >nul 2>&1
if %errorlevel% neq 0 (
    echo [INFO] PyInstaller is not installed. Installing PyInstaller now...
    python -m pip install --upgrade pyinstaller
    if %errorlevel% neq 0 (
        echo [ERROR] Failed to install PyInstaller. Check internet connection.
        echo.
        pause
        exit /b 1
    )
)

:: 3. Run PyInstaller build
echo [INFO] Building executable using RobloxMCPManager.spec...
echo.
python -m PyInstaller --clean RobloxMCPManager.spec

:: 4. Verify output
if exist "dist\RobloxMCPManager.exe" (
    echo.
    echo [INFO] Syncing binary to root directory...
    copy /y "dist\RobloxMCPManager.exe" "RobloxMCPManager.exe" >nul
    echo.
    echo ========================================================
    echo  [SUCCESS] Software built successfully!
    echo  Output Location: %~dp0RobloxMCPManager.exe
    echo ========================================================
) else (
    echo.
    echo ========================================================
    echo  [ERROR] Build failed. Please review the log output above.
    echo ========================================================
)

echo.
pause
