#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/mc/perf/view16/server.sh <empty dir> <rcon password> -- vanilla 1.20.1 server of the view distance 16 benchmark
# (seed 1234, port 25611, RCON 25711, loopback only). PID in <dir>/pid, console input in <dir>/in.
# Env: JAR (server jar), JAVA.
set -eu
DIR=${1:?empty dir}
PASSWORD=${2:?rcon password}
JAR=${JAR:-/root/.w5/jars/server-1.20.1.jar}
printf '%s\n' online-mode=false server-ip=127.0.0.1 server-port=25611 level-seed=1234 view-distance=16 simulation-distance=5 \
    spawn-protection=0 enforce-secure-profile=false gamemode=creative force-gamemode=true difficulty=peaceful \
    spawn-monsters=false spawn-animals=false spawn-npcs=false max-tick-time=-1 enable-rcon=true \
    "rcon.password=$PASSWORD" rcon.port=25711 broadcast-rcon-to-ops=false > "$DIR/server.properties"
echo eula=true > "$DIR/eula.txt"
cd "$DIR"
mkfifo in
setsid nohup "${JAVA:-/usr/bin/java}" -Xmx4G -jar "$JAR" --nogui <>in > out.log 2>&1 &
echo $! > pid
