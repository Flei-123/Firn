# Throwaway image with a real Orca, its registry and a silent speech server.
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    orca at-spi2-core dbus xvfb xauth xdotool x11-utils python3 python3-dbus \
    python3-gi python3-speechd gir1.2-atspi-2.0 fonts-dejavu-core \
 && rm -rf /var/lib/apt/lists/*
