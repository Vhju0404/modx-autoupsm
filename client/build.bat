@echo off
setlocal
cd /d "%~dp0"

if /i "%~1"=="aot" goto :aot
if /i "%~1"=="publish" goto :publish

echo [build] Compiling managed Release build...
dotnet build src\NroClientBase.csproj -c Release
if errorlevel 1 exit /b 1
echo [build] Done: src\bin\Release\net10.0\NroClient250.exe
exit /b 0

:publish
echo [build] Publishing Self-Contained Single-File Trimmed win-x64 to dist\ ...
dotnet publish src\NroClientBase.csproj -c Release -r win-x64 --self-contained true -p:PublishAot=false -p:PublishSingleFile=true -p:PublishTrimmed=true -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true -o dist -v minimal
if errorlevel 1 exit /b 1
if exist "dist\*.pdb" del /f /q "dist\*.pdb" >nul 2>nul
echo [build] Done: dist\NroClient250.exe
exit /b 0

:aot
echo [build] Publishing NativeAOT win-x64 to dist\ (requires VS Desktop C++ workload)...
dotnet publish src\NroClientBase.csproj -c Release -r win-x64 -p:PublishAot=true -o dist -v minimal
if errorlevel 1 exit /b 1
echo [build] Done: dist\NroClient250.exe
exit /b 0
