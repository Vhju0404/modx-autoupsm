@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"

echo === [1/3] Build ban clean-room v262 moi nhat ===
call build.bat
if errorlevel 1 exit /b 1

echo === [2/3] Dong goi ban sach 100%% (KHONG kem data/ va rms dang nhap) ===
set STAGE=release\ModX_HTeam_AutoUpSM_v262
set ZIP=release\ModX_HTeam_AutoUpSM_v262_Public.zip
if exist "%STAGE%" rmdir /s /q "%STAGE%"
if exist "%ZIP%" del /f /q "%ZIP%"
mkdir "%STAGE%\game"

copy /Y "ModX_HTeam_AutoUpSM.exe" "%STAGE%\" >nul
if errorlevel 1 exit /b 1
copy /Y "README.md" "%STAGE%\" >nul
if errorlevel 1 exit /b 1
copy /Y "HDSD.md" "%STAGE%\" >nul
if errorlevel 1 exit /b 1
copy /Y "HDSD.txt" "%STAGE%\" >nul
if errorlevel 1 exit /b 1
copy /Y "game\NroClient250.exe" "%STAGE%\game\" >nul
if errorlevel 1 exit /b 1
copy /Y "game\nro-swarm.exe" "%STAGE%\game\" >nul
if errorlevel 1 exit /b 1
xcopy /E /I /Y "game\assets" "%STAGE%\game\assets" >nul
if errorlevel 1 exit /b 1

echo === [3/3] Nen file ZIP phat hanh ===
powershell -NoProfile -Command "Compress-Archive -Path '%STAGE%\*' -DestinationPath '%ZIP%' -Force"
if errorlevel 1 exit /b 1

echo === XONG! File share sach 100%% tai: %ZIP% ===
