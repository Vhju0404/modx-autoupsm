@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"

echo === [1/3] Build ban Full Rust v3.2.5 (1 Click Tao Acc - Qua Nappa + update.exe) ===
call build.bat
if errorlevel 1 exit /b 1

echo === [2/3] Dong goi ban sach 100%% Full Rust (Client Full v250 + Swarm SLL + update.exe, KHONG data/, KHONG reg_backup/) ===
set STAGE=release\ModX_HTeam_AutoUpSM_v325_FullRust_Public
set ZIP=release\ModX_HTeam_AutoUpSM_v325_FullRust_Public.zip
if exist "%STAGE%" rmdir /s /q "%STAGE%"
if exist "%ZIP%" del /f /q "%ZIP%"
mkdir "%STAGE%\game"

copy /Y "ModX_HTeam_AutoUpSM.exe" "%STAGE%\" >nul
if errorlevel 1 exit /b 1
copy /Y "update.exe" "%STAGE%\" >nul
if errorlevel 1 exit /b 1
if exist "README.md" copy /Y "README.md" "%STAGE%\" >nul
if exist "HDSD.md" copy /Y "HDSD.md" "%STAGE%\" >nul
if exist "HDSD.txt" copy /Y "HDSD.txt" "%STAGE%\" >nul
copy /Y "game\nro-client.exe" "%STAGE%\game\" >nul
if errorlevel 1 exit /b 1
copy /Y "game\nro-swarm.exe" "%STAGE%\game\" >nul
if errorlevel 1 exit /b 1
xcopy /E /I /Y /Q "game\assets" "%STAGE%\game\assets" >nul

if exist "%STAGE%\data" rmdir /s /q "%STAGE%\data"
if exist "%STAGE%\reg_backup" rmdir /s /q "%STAGE%\reg_backup"
if exist "%STAGE%\game\reg_backup" rmdir /s /q "%STAGE%\game\reg_backup"
if exist "%STAGE%\game\rms_cache" rmdir /s /q "%STAGE%\game\rms_cache"
for /r "%STAGE%" %%f in (*.log *.pdb *.key) do del /f /q "%%f" 2>nul

echo === [3/3] Nen file ZIP phat hanh ===
powershell -NoProfile -Command "Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::CreateFromDirectory((Resolve-Path '%STAGE%').Path, (Join-Path (Get-Location).Path '%ZIP%'), [System.IO.Compression.CompressionLevel]::Optimal, $false)"
if errorlevel 1 exit /b 1

echo === XONG! File share sach 100%% Full Rust tai: %ZIP% ===
