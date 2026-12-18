@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"

echo === [1/3] Build ban Full Rust v3.0.0 moi nhat ===
call build.bat
if errorlevel 1 exit /b 1

echo === [2/3] Dong goi ban sach 100%% Full Rust (KHONG .NET, KHONG Go, KHONG data/) ===
set STAGE=release\ModX_HTeam_AutoUpSM_v300_FullRust
set ZIP=release\ModX_HTeam_AutoUpSM_v300_FullRust_Public.zip
if exist "%STAGE%" rmdir /s /q "%STAGE%"
if exist "%ZIP%" del /f /q "%ZIP%"
mkdir "%STAGE%\game"

copy /Y "ModX_HTeam_AutoUpSM.exe" "%STAGE%\" >nul
if exist "README.md" copy /Y "README.md" "%STAGE%\" >nul
if exist "HDSD.md" copy /Y "HDSD.md" "%STAGE%\" >nul
if exist "HDSD.txt" copy /Y "HDSD.txt" "%STAGE%\" >nul
copy /Y "game\nro-swarm.exe" "%STAGE%\game\" >nul
copy /Y "game\nro-viewer.exe" "%STAGE%\game\" >nul
xcopy /E /I /Y "game\assets" "%STAGE%\game\assets" >nul

echo === [3/3] Nen file ZIP phat hanh ===
powershell -NoProfile -Command "Compress-Archive -Path '%STAGE%\*' -DestinationPath '%ZIP%' -Force"
if errorlevel 1 exit /b 1

echo === XONG! File share sach 100%% Full Rust tai: %ZIP% ===
