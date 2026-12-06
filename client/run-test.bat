@echo off
setlocal
cd /d "%~dp0"

set "BIN=dist\NroClient250.exe"
if not exist "%BIN%" set "BIN=src\bin\Release\net10.0\NroClient250.exe"
if not exist "%BIN%" (
    echo [test] Binary not found. Run build.bat or build.bat aot first.
    exit /b 1
)

set "OUTLOG=%TEMP%\nro250-selftest-%RANDOM%.log"
echo [test] Running ModKit --selftest on %BIN% ...
"%BIN%" --selftest > "%OUTLOG%" 2>&1
set "RC=%ERRORLEVEL%"
if exist "%OUTLOG%" (
    type "%OUTLOG%"
    del /q "%OUTLOG%" >nul 2>&1
)
if not "%RC%"=="0" (
    echo [test] Selftest FAILED rc=%RC%
    exit /b %RC%
)

set "TMPDATA=%TEMP%\nro250-base-smoke-%RANDOM%"
set "NRO250_DATA_DIR=%TMPDATA%"
echo [test] Running headless 15-frame smoke test...
"%BIN%" --frames 15 --hidden --size 320x200 --empty
set "RC=%ERRORLEVEL%"
if exist "%TMPDATA%" rmdir /s /q "%TMPDATA%"
if not "%RC%"=="0" (
    echo [test] Headless smoke FAILED rc=%RC%
    exit /b %RC%
)
echo [test] ALL PASS
exit /b 0
