@echo off
setlocal
set ROOT=%~dp0

echo ==========================================
echo   Veloce Browser - Release Build Pipeline
echo ==========================================

powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\build-release.ps1"
if errorlevel 1 goto :fail

powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\package-portable.ps1"
if errorlevel 1 goto :fail

powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\build-installer.ps1"
if errorlevel 1 goto :fail

powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\verify-release.ps1"
if errorlevel 1 goto :fail

echo.
echo Release artifacts ready in: %ROOT%dist
exit /b 0

:fail
echo.
echo [ERROR] Build-Veloce failed with exit code %errorlevel%.
exit /b %errorlevel%
