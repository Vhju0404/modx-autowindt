@echo off
setlocal
cd /d "%~dp0"

set "TMP_CLS=%TEMP%\modx_autowindt_cls"
where javac >nul 2>&1
if not errorlevel 1 (
  echo [1/3] Bien dich Java Engine ^(lib\runner.jar^)...
  if exist "%TMP_CLS%" rmdir /s /q "%TMP_CLS%"
  mkdir "%TMP_CLS%"
  javac -encoding UTF-8 -cp "lib\runner.jar;lib\bridge.jar" -d "%TMP_CLS%" engine_src\nrojvm\host\*.java
  if errorlevel 1 (
    echo [LOI] Bien dich Java that bai!
    rmdir /s /q "%TMP_CLS%" 2>nul
    exit /b 1
  )
  jar uf "lib\runner.jar" -C "%TMP_CLS%" .
  if errorlevel 1 (
    echo [LOI] Dong goi lib\runner.jar that bai!
    rmdir /s /q "%TMP_CLS%" 2>nul
    exit /b 1
  )
  rmdir /s /q "%TMP_CLS%" 2>nul
)

echo [2/3] Chay Unit Test va bien dich ModX_HTeam_AutoWinDT.exe ^(Golang^)...
go test -count=1 ./...
if errorlevel 1 (
  echo [LOI] Unit Test Go that bai!
  exit /b 1
)
go build -ldflags="-s -w -H=windowsgui" -o ModX_HTeam_AutoWinDT.exe .
if errorlevel 1 (
  echo [LOI] Bien dich Go that bai!
  exit /b 1
)
echo [3/3] Hoan tat: ModX_HTeam_AutoWinDT.exe
