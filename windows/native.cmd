@echo off
setlocal
cd /d "%~dp0.."
cargo build --release --locked --lib --target x86_64-pc-windows-msvc
if errorlevel 1 exit /b 1
cl.exe /nologo /std:c++17 /EHsc /MD /O2 /LD /Fotarget\Recycle.obj windows\Recycle.cpp ^
  /link /OUT:target\uklid_core.dll /IMPLIB:target\uklid_core.lib ^
  /EXPORT:uklid_begin /EXPORT:uklid_cancel /EXPORT:uklid_progress /EXPORT:uklid_scan /EXPORT:uklid_sdk_preview /EXPORT:uklid_sdk_remove /EXPORT:uklid_docker_preview /EXPORT:uklid_docker_remove /EXPORT:uklid_take /EXPORT:uklid_free ^
  target\x86_64-pc-windows-msvc\release\uklid.lib shell32.lib ole32.lib uuid.lib ^
  kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib
exit /b %errorlevel%
