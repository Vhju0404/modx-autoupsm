@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"

set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if exist "C:\Tools\mingw64\bin" set "PATH=C:\Tools\mingw64\bin;%PATH%"

if not exist "game" mkdir "game"
if not exist "game\assets\files" (
    echo [ERROR] Thieu thu muc game\assets\files! Hay copy thu muc assets cua ban v250 vao game\assets.
    exit /b 1
)

set "UP_ESC=%USERPROFILE:\=\\%"
set "DSK_ESC=%USERPROFILE:\=\\%\\OneDrive\\Desktop"
set "CD_ESC=%CD:\=\\%"
set "RF_CFG=build.rustflags=[\"-C\",\"link-self-contained=yes\",\"--remap-path-prefix=%UP_ESC%=/u\",\"--remap-path-prefix=%DSK_ESC%=/d\",\"--remap-path-prefix=%CD_ESC%=/src\"]"

echo === [1/3] Chay toan bo Unit + Integration Test Workspace Full Rust (rustc 1.77.2) ===
cargo +1.77.2 test --workspace --config "%RF_CFG%"
if errorlevel 1 exit /b 1

echo === [2/3] Build 4 file EXE 100%% Pure Rust (Win Server 2012 R2 - Win 11, pure msvcrt.dll) ===
cargo +1.77.2 build --release --workspace --config "%RF_CFG%"
if errorlevel 1 exit /b 1

copy /Y "target\release\ModX_HTeam_AutoUpSM.exe" "ModX_HTeam_AutoUpSM.exe" >nul
if errorlevel 1 exit /b 1
copy /Y "target\release\update.exe" "update.exe" >nul
if errorlevel 1 exit /b 1
copy /Y "target\release\nro-swarm.exe" "game\nro-swarm.exe" >nul
if errorlevel 1 exit /b 1
copy /Y "target\release\nro-client.exe" "game\nro-client.exe" >nul
if errorlevel 1 exit /b 1

echo === [3/3] Kiem tra tuong thich Win Server 2012 R2 (DLL Import Audit) ===
where objdump >nul 2>&1
if %ERRORLEVEL%==0 (
    for %%F in ("ModX_HTeam_AutoUpSM.exe" "update.exe" "game\nro-swarm.exe" "game\nro-client.exe") do (
        objdump -p %%F | findstr /I "api-ms-win- ProcessPrng bcryptprimitives WaitOnAddress" >nul
        if not errorlevel 1 (
            echo [ERROR] %%F chua DLL/symbol khong tuong thich Win Server 2012 R2!
            exit /b 1
        )
        echo [OK] %%F - Pure Win2012R2+ msvcrt.dll clean!
    )
)

echo === HOAN TAT FULL RUST v3.2.5 (1 Click Tao Acc - Qua Nappa + Phu Kien Dong + Tram 5 Gop All Acc Ranh + update.exe)! ===
exit /b 0
