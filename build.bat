@echo off
setlocal
cd /d "%~dp0"

echo [1/2] Bien dich ModX_HTeam_AutoWinDT.exe (Golang)...
go build -ldflags="-s -w -H=windowsgui" -o ModX_HTeam_AutoWinDT.exe .
if errorlevel 1 (
  echo [LOI] Bien dich Go that bai!
  exit /b 1
)
echo [2/2] Hoan tat: ModX_HTeam_AutoWinDT.exe
