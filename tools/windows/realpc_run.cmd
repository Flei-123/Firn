@echo off
rem SPDX-License-Identifier: MPL-2.0
rem Runs on the Windows PC, started by realpc.sh: one kit folder after the other, output and exit code into out\.
set ROOT=%~dp0
mkdir "%ROOT%out" 2>nul
set PY="%ROOT%python\python.exe"
%PY% --version > "%ROOT%out\env.txt" 2>&1
ver >> "%ROOT%out\env.txt"
for %%K in (%*) do call :run %%K
exit /b 0

:run
for /d %%D in ("%ROOT%kits\%1\*") do (
  pushd "%%D"
  %PY% run.py > "%ROOT%out\%1.txt" 2>&1
  call echo %%errorlevel%%> "%ROOT%out\%1.exit"
  popd
)
exit /b 0
