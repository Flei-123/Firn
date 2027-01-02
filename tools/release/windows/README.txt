Firn for Windows (x86-64): toolchain manager, compiler, formatter, VS Code extension.

1. Unzip.
2. Double-click INSTALL.cmd (needs the network: it fetches the release from the channel and installs it).
3. Open a new terminal: firn version ; firn new hello ; cd hello ; firn run
4. Later: firn update (always the newest release of the channel, like pip install -U).
5. VS Code: open the folder, open a .fi file, press F5.

Layout: %LOCALAPPDATA%\firn\versions\<version>\{bin,lib,templates}, bin\ holds the firn.exe / firnc.exe shims that find the current version.
Contents of a version: bin\firnc.exe, bin\firn.exe, bin\firnfmt.exe, lib\ (standard library), templates\ (for firn new),
vscode-firn-*.vsix, licenses\.
