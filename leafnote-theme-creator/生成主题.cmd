@echo off
setlocal
if "%~1"=="" goto help
python -X utf8 "%~dp0scripts\leaf.py" make "%~f1"
pause
exit /b
:help
echo Drag a theme JSON file onto this script.
pause
