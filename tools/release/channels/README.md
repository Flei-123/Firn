# tools/release/channels

Serves `/root/firn-publish/channels` read-only over HTTP (`server.py`, port 8111, systemd `firn-channels.service`). Only manifests, release archives and the two installers are answered; everything else is 404.

Public address: `https://playground.fleitec.com/firn/` (NPM, LXC 101): `nginx-location.conf` is the `location /firn/` block inside the playground server of `/opt/npm/data/nginx/custom/http.conf`. The firewall (`/etc/nftables.conf`) lets only the NPM host (192.168.1.51) reach port 8111.

Client channel URL: `https://playground.fleitec.com/firn` (then `/<channel>/manifest.json`). Docs: `docs/TOOLCHAIN.md`.
