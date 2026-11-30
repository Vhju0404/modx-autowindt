@echo off
rem Goi tu cac file Chay-*.bat (thu muc hien tai = thu muc goi). Dat JBIN = thu muc co java.exe va javaw.exe.
rem Java tren Windows doc duong dan cai dat cua chinh no theo bang ma ANSI, nen khong chay duoc tu thu muc co chu
rem co dau ("could not find java.dll" hoac "net.dll: Can't find dependent libraries"). Duong dan ngan 8.3 va
rem junction khong giup duoc vi Java tu doi ve duong dan that. Cach chay duoc: chep bo jre 1 lan sang
rem ProgramData\NRO-Jar\java-25.0.2 (khong dau). Game, du lieu va log van nam trong thu muc nay.
rem Moi lan chay, Java tu kiem tra (--probe: nap thu vien mang, do hoa, font, ghi thu muc data) truoc khi mo game.
set "JBIN="
call :probe "jre\bin"
if not errorlevel 1 goto local

set "JROOT=%ProgramData%"
if "%JROOT%"=="" set "JROOT=%SystemDrive%\ProgramData"
set "JCOPY=%JROOT%\NRO-Jar\java-25.0.2"
rem Ban thu truoc tao lien ket jre-25.0.2 o day; lien ket do khong dung duoc nua (rmdir chi xoa lien ket).
rmdir "%JROOT%\NRO-Jar\jre-25.0.2" >nul 2>&1
call :probe "%JCOPY%\bin"
if not errorlevel 1 goto copied
echo Thu muc nay co chu co dau nen Java khong chay thang duoc.
echo Dang chep Java sang "%JCOPY%" (chi lam 1 lan, mat vai giay)...
xcopy "jre" "%JCOPY%\" /e /i /q /h /y >nul
call :probe "%JCOPY%\bin"
if not errorlevel 1 goto copied

echo.
echo KHONG CHAY DUOC JAVA. Thong bao loi:
"%JCOPY%\bin\java.exe" -XX:-UsePerfData -cp "lib\host.jar;lib\bridge.jar" nrojvm.host.Main --probe --jar lib\nro.jar --shim lib\shim.jar --data data
echo.
echo Cach khac: chep ca thu muc nay ra C:\NRO-Jar-Thu (ten khong dau) roi chay lai.
echo.
goto :eof

:local
set "JBIN=jre\bin"
goto :eof

:copied
set "JBIN=%JCOPY%\bin"
goto :eof

:probe
"%~1\java.exe" -XX:-UsePerfData -XX:TieredStopAtLevel=1 -cp "lib\host.jar;lib\bridge.jar" nrojvm.host.Main --probe --jar lib\nro.jar --shim lib\shim.jar --data data >nul 2>&1
exit /b %errorlevel%
