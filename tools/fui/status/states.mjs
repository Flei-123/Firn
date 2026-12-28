// SPDX-License-Identifier: MPL-2.0
// Prints every static symbol state of the mockup set as JSON {name: svg}; gen.py turns them into outlines.
import * as s from './symbols.mjs';
import { DEVICES, deviceIcon } from './devices.mjs';

const out = {};
for (let level = 0; level <= 3; level++) {
  out[`wifi_${level}`] = s.wifi({ level });
  out[`wifi_locked_${level}`] = s.wifi({ level, locked: true });
  out[`wifi_noweb_${level}`] = s.wifi({ level, link: 'noweb' });
}
out.wifi_off = s.wifi({ link: 'off' });
out.wifi_busy = s.wifi({ link: 'busy' });
// One arrow each: gen.py keeps only the lit triangle of these.
const arrows = (flow) => s.frame(30, `<g fill="currentColor">${s.traffic(flow)}</g>`);
out.wifi_up = arrows({ up: true });
out.wifi_down = arrows({ down: true });
out.lan_ok = s.lan({});
out.lan_noweb = s.lan({ link: 'noweb' });
out.lan_none = s.lan({ link: 'none' });
for (const mode of ['off', 'on', 'scan', 'linked']) out[`bt_${mode}`] = s.bluetooth(mode);
const speaker = (volume, muted = false, output = 'speaker') => s.sound({ volume, muted, output });
out.sound_muted = speaker(0, true);
out.sound_quiet = speaker(0.5);
out.sound_low = speaker(25);
out.sound_high = speaker(80);
out.headphones = speaker(40, false, 'headphones');
out.headphones_muted = speaker(40, true, 'headphones');
for (const type of Object.keys(DEVICES)) out[`device_${type}`] = deviceIcon(type);
for (const name of ['dnd', 'bell', 'mic', 'micOff', 'micLive', 'cameraLive', 'vpn', 'update', 'night', 'leaf', 'dark', 'grid', 'plane', 'snip', 'sun', 'previous', 'next', 'pause', 'gear', 'play']) out[`plain_${name}`] = s.plain(name);
for (const charge of Array.from({ length: 101 }, (_, i) => i)) out[`battery_${charge}`] = s.battery({ charge });
out.battery_bolt = s.battery({ charge: 0, plugged: true });
console.log(JSON.stringify(out));
