Firn for Windows (x86-64): toolchain manager, compiler, formatter, VS Code extension.

1. Unzip.
2. Double-click INSTALL.cmd (needs the network: it fetches the release from the channel and installs it).
3. Open a new terminal: firn version ; firn new hello ; cd hello ; firn run
4. Later: firn update (always the newest release of the channel, like pip install -U).
5. VS Code: open the folder, open a .fi file, press F5.

Layout: %LOCALAPPDATA%\firn\versions\<version>\{bin,lib,templates}, bin\ holds the firn.exe / firnc.exe shims that find the current version.
Contents of a version: bin\firnc.exe, bin\firn.exe, bin\firnfmt.exe, bin\as.exe and ld.exe (GNU binutils for MinGW, used as
x86_64-w64-mingw32-as/ld by firnc for object files (-c) and DLLs (--shared) only; programs need neither), lib\
(standard library), templates\ (for firn new), vscode-firn-*.vsix, licenses\.
GNU binutils (GPLv3) comes unmodified from MSYS2: https://packages.msys2.org/package/mingw-w64-x86_64-binutils
