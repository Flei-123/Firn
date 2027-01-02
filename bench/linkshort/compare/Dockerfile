# Build and measurement environment of run.sh: every server is built (except
# Firn's) and run here, as nobody and without network.
FROM debian:trixie
RUN apt-get update && apt-get install -y --no-install-recommends \
    gcc clang lld libc6-dev git nodejs sqlite3 python3 ca-certificates util-linux
