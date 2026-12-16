@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"

set GO_BIN=%USERPROFILE%\sdk\go1.20.14\bin\go.exe
if not exist "%GO_BIN%" set GO_BIN=go

echo === [1/5] Publish Clean-Room .NET 10 Client (game\NroClient250.exe) + Selftest ===
if not exist "game" mkdir "game"
if not exist "game\assets\files" (
    echo [ERROR] Thieu thu muc game\assets\files! Hay copy thu muc assets cua ban v250 vao game\assets.
    exit /b 1
)
dotnet publish "client\src\NroClientBase.csproj" -c Release -r win-x64 --self-contained true -p:PublishAot=false -p:PublishSingleFile=true -p:PublishTrimmed=true -p:TrimMode=full -p:EnableCompressionInSingleFile=true -p:DebugType=none -p:DebugSymbols=false -o "game"
if errorlevel 1 exit /b 1
set "OUTLOG=%TEMP%\nro250-upsm-selftest-%RANDOM%.log"
"game\NroClient250.exe" --selftest > "%OUTLOG%" 2>&1
set "SELFRC=%ERRORLEVEL%"
if exist "%OUTLOG%" (
    type "%OUTLOG%"
    del /q "%OUTLOG%" >nul 2>&1
)
if not "%SELFRC%"=="0" exit /b %SELFRC%

echo === [2/5] Build Clean-Room Rust IOCP Swarm (game\nro-swarm.exe) ===
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if exist "C:\Tools\mingw64\bin" set "PATH=C:\Tools\mingw64\bin;%PATH%"
pushd swarm-rs
set "UP_ESC=%USERPROFILE:\=\\%"
set "CD_ESC=%CD:\=\\%"
cargo test --quiet --config "build.rustflags=[\"--remap-path-prefix=%UP_ESC%=/u\",\"--remap-path-prefix=%CD_ESC%=/src\"]"
if errorlevel 1 (
    popd
    exit /b 1
)
cargo build --release --config "build.rustflags=[\"--remap-path-prefix=%UP_ESC%=/u\",\"--remap-path-prefix=%CD_ESC%=/src\"]"
if errorlevel 1 (
    popd
    exit /b 1
)
copy /Y "target\release\nro-swarm.exe" "..\game\nro-swarm.exe" >nul
if errorlevel 1 (
    echo [ERROR] Khong the ghi de game\nro-swarm.exe — hay dong ModX_HTeam_AutoUpSM.exe / nro-swarm.exe dang chay!
    popd
    exit /b 1
)
popd

echo === [3/5] Chay Unit + Cross-Process E2E Test Golang (%GO_BIN%) ===
del /f /q rsrc_windows_*.syso >nul 2>&1
"%GO_BIN%" test -count=1 ./...
if errorlevel 1 exit /b 1

echo === [4/5] Nhung Icon MOD X - H TEAM va Manifest (go-winres) ===
set WINRES_BIN=%USERPROFILE%\go\bin\go-winres.exe
if not exist "%WINRES_BIN%" set WINRES_BIN=go-winres
"%WINRES_BIN%" make --in winres\winres.json --arch amd64
if errorlevel 1 exit /b 1

echo === [5/5] Build ModX_HTeam_AutoUpSM.exe (trimpath + Go 1.20.14 - Win Server 2012 R2 den Win 11) ===
set CGO_ENABLED=0
"%GO_BIN%" build -trimpath -ldflags "-w -s -H windowsgui" -o ModX_HTeam_AutoUpSM.exe .
set "GOBUILDRC=%ERRORLEVEL%"
del /f /q rsrc_windows_*.syso >nul 2>&1
if not "%GOBUILDRC%"=="0" exit /b %GOBUILDRC%

echo === HOAN TAT! Mo ModX_HTeam_AutoUpSM.exe de su dung ===
