@echo off
setlocal
cd /d "%~dp0.."
cargo build --release --locked --lib --target x86_64-pc-windows-msvc
if errorlevel 1 exit /b 1
cl.exe /nologo /std:c++17 /EHsc /MD /O2 /LD /Fotarget\Recycle.obj windows\Recycle.cpp ^
  /link /OUT:target\volno_core.dll /IMPLIB:target\volno_core.lib ^
  /EXPORT:volno_begin /EXPORT:volno_cancel /EXPORT:volno_progress /EXPORT:volno_scan /EXPORT:volno_sdk_preview /EXPORT:volno_sdk_remove /EXPORT:volno_docker_preview /EXPORT:volno_docker_remove /EXPORT:volno_take /EXPORT:volno_free ^
  target\x86_64-pc-windows-msvc\release\volno.lib shell32.lib ole32.lib uuid.lib ^
  kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib
exit /b %errorlevel%
