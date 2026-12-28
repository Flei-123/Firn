// Bluetooth device types: solid symbols and the sample list of the panel.
import { frame, HEADPHONES, solid } from './symbols.mjs';

/* Sub-paths for the even-odd rule: a shape inside another one becomes a hole. */
const box = (x, y, w, h, r) => `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1-${r} ${r}h${2 * r - w}a${r} ${r} 0 0 1-${r}-${r}v${2 * r - h}a${r} ${r} 0 0 1 ${r}-${r}z`;
const dot = (x, y, r) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0-${2 * r} 0z`;
const keys = (y, xs) => xs.map((x) => dot(x, y, 1.05)).join('');

const CAR = 'M5.2 10.2 6.6 5.9A2.6 2.6 0 0 1 9.1 4.1h5.8a2.6 2.6 0 0 1 2.5 1.8l1.4 4.3a3 3 0 0 1 2.2 2.9v4.4a1 1 0 0 1-1 1h-.6v1a1.4 1.4 0 0 1-1.4 1.4h-.7a1.4 1.4 0 0 1-1.4-1.4v-1H7.6v1a1.4 1.4 0 0 1-1.4 1.4h-.7a1.4 1.4 0 0 1-1.4-1.4v-1H4a1 1 0 0 1-1-1v-4.4a3 3 0 0 1 2.200-2.900zM7.700 9.900h8.600l-1.100-3.300a.8.8 0 0 0-.8-.6H9.600a.8.8 0 0 0-.8.6z';
const GAMEPAD = 'M7.500 5.500h9a5.800 5.800 0 0 1 5.700 5l.7 5.300a3 3 0 0 1-5.200 2.400L15.400 15.700H8.600l-2.300 2.500a3 3 0 0 1-5.200-2.400l.7-5.300a5.800 5.800 0 0 1 5.700-5zM7.100 8.100v1.700H5.400v1.800h1.700v1.700h1.800v-1.700h1.700V9.800H8.900V8.100z';
const PRINTER = 'M5 7.800h14a2.800 2.800 0 0 1 2.800 2.800v5a1.900 1.900 0 0 1-1.900 1.900h-1.200v-3.700H5.300v3.700H4.100a1.900 1.900 0 0 1-1.900-1.900v-5A2.800 2.800 0 0 1 5 7.800z';

const SHAPES = {
  headphones: HEADPHONES,
  buds: `<g fill="currentColor"><circle cx="6.600" cy="7.400" r="4.300"/><rect x="7.300" y="7" width="3.600" height="14" rx="1.800"/><circle cx="17.400" cy="7.400" r="4.300"/><rect x="13.100" y="7" width="3.600" height="14" rx="1.800"/></g>`,
  speaker: solid(box(5, 1.8, 14, 20.4, 3.6) + dot(12, 6.4, 1.6) + dot(12, 14.6, 4.2) + dot(12, 14.6, 1.7)),
  watch: solid(`M8.600 1.600h6.800l.8 3.200H7.800zM7.800 19.200h8.400l-.8 3.200H8.600z${box(4.8, 5.6, 14.4, 12.8, 4)}M10.900 8.500h2.200v2.800h2.400v2.200h-4.600z`),
  car: solid(CAR + dot(6.9, 14, 1.3) + dot(17.1, 14, 1.3)),
  laptop: solid(`${box(3.8, 3.8, 16.4, 12, 2.4)}${box(6, 6, 12, 7.6, 0.6)}M1.600 17.200h20.800c0 1.900-1.100 3-2.800 3H4.400c-1.700 0-2.800-1.100-2.800-3z`),
  phone: solid(box(6, 1.6, 12, 20.8, 3) + box(8.2, 4.2, 7.6, 12.8, 0.6) + box(10.2, 18.8, 3.6, 1.5, 0.75)),
  tv: solid(`${box(1.8, 3.4, 20.4, 14, 2.8)}${box(4, 5.6, 16, 9.6, 0.8)}${box(7, 18.9, 10, 2.2, 1.1)}`),
  mouse: solid('M12 2.200a6.500 6.500 0 0 1 6.500 6.500v6.600a6.500 6.500 0 0 1-13 0V8.700A6.500 6.500 0 0 1 12 2.200zm-1.200 3.600v4h2.400v-4z'),
  keyboard: solid(box(1.6, 5, 20.8, 14, 3) + keys(8.9, [5.6, 8.8, 12, 15.2, 18.4]) + keys(12.1, [5.6, 8.8, 12, 15.2, 18.4]) + box(7.6, 14.4, 8.8, 2, 1)),
  gamepad: solid(GAMEPAD + dot(14.9, 12.2, 1.2) + dot(17.5, 9.4, 1.2)),
  printer: solid(`${box(6.6, 2, 10.8, 4.4, 1)}${PRINTER}${box(7, 15.200, 10, 6.8, 1.2)}`),
};
export const deviceIcon = (type, size = 24) => frame(24, SHAPES[type], size);

/** Sample devices by type; `mine` ones are paired and listed in the panel, `audio` ones can play sound. */
export const DEVICES = {
  buds: { label: 'Ohrhörer', name: 'Redmi Buds 4 Pro', charge: 80, audio: true, mine: true },
  headphones: { label: 'Kopfhörer', name: 'Kopfhörer', charge: 65, audio: true },
  speaker: { label: 'Lautsprecher', name: 'JBL Charge 5', charge: 55, audio: true, mine: true },
  watch: { label: 'Uhr', name: 'Huawei Watch GT 2', charge: 72, mine: true },
  car: { label: 'Auto', name: 'My VW 1744', audio: true, mine: true },
  laptop: { label: 'Laptop', name: 'HOLO-LAPTOP-3', mine: true },
  phone: { label: 'Handy', name: 'Handy von Justin', charge: 65 },
  mouse: { label: 'Maus', name: 'Maus', charge: 90, mine: true },
  keyboard: { label: 'Tastatur', name: 'Tastatur', charge: 40 },
  gamepad: { label: 'Controller', name: 'Controller', charge: 30 },
  tv: { label: 'Fernseher', name: 'Fernseher' },
  printer: { label: 'Drucker', name: 'Drucker' },
};
