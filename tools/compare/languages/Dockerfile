# Common measurement environment: every compiler runs on the same libc, linker and valgrind.
FROM debian:trixie
RUN apt-get update && apt-get install -y --no-install-recommends clang lld llvm gcc libc6-dev valgrind python3 ca-certificates
