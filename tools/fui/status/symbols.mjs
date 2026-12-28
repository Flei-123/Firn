// Status symbols: solid shapes on a 24 px high grid. Lit parts are full, missing parts stay visible but dim.
const DIM = 0.32;
const OFF = 0.55;
const WARN = '#ffb340';
const GOOD = '#3ddc84';
const LOW = '#ff5d5d';
const SAVE = '#ffd23f';
const LOW_CHARGE = 15;

let ids = 0;

export const frame = (width, body, size) => `<svg class="sym" width="${(width * size) / 24}" height="${size}" viewBox="0 0 ${width} 24">${body}</svg>`;
const lit = (on) => (on ? 1 : DIM);

/** Draws `shape` with a gap around `badge`, so a small sign stays readable on top of a solid symbol. */
function withBadge(shape, badge, gap) {
  const id = `cut${ids++}`;
  return `<mask id="${id}" maskUnits="userSpaceOnUse" x="-4" y="-4" width="60" height="32"><rect x="-4" y="-4" width="60" height="32" fill="#fff"/>${gap}</mask><g mask="url(#${id})">${shape}</g>${badge}`;
}

const SLASH = 'M4.500 3.500 20 20.500';
const slashed = (shape, dx = 0) => withBadge(`<g opacity="${OFF}">${shape}</g>`,
  `<path transform="translate(${dx})" d="${SLASH}" stroke="currentColor" stroke-width="2.300" stroke-linecap="round"/>`,
  `<path transform="translate(${dx})" d="${SLASH}" stroke="#000" stroke-width="6" stroke-linecap="round"/>`);

/* Wi-Fi: a wedge and two bands around one centre. The free corners carry traffic (left) and generation or warning (right). */
const FAN = { x: 15, y: 21, half: (46 * Math.PI) / 180, bands: [9.6, 15.4], wedge: 5 };
const onFan = (radius, side) => `${(FAN.x + side * radius * Math.sin(FAN.half)).toFixed(2)} ${(FAN.y - radius * Math.cos(FAN.half)).toFixed(2)}`;
const band = (radius, on, step) => `<path class="band b${step}" d="M${onFan(radius, -1)}A${radius} ${radius} 0 0 1 ${onFan(radius, 1)}" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" opacity="${lit(on)}"/>`;
const fan = (level) => `<path class="band b1" d="M${FAN.x} ${FAN.y - 0.6}L${onFan(FAN.wedge, -1)}A${FAN.wedge} ${FAN.wedge} 0 0 1 ${onFan(FAN.wedge, 1)}z" fill="currentColor" stroke="currentColor" stroke-width="1.200" stroke-linejoin="round" opacity="${lit(level > 0)}"/>${FAN.bands.map((radius, i) => band(radius, level > i + 1, i + 2)).join('')}`;

const exclaim = (x) => {
  const mark = (color, extra) => `<path d="M${x} 11v5.600M${x} 21.200v.01" stroke="${color}" stroke-width="${2.800 + extra}" stroke-linecap="round"/>`;
  return [mark(WARN, 0), mark('#000', 3.200)];
};
const LOCK = (color, grow) => `<g transform="translate(24.800 17.600)" stroke="${color}" stroke-width="${grow}"><rect x="-3.600" y="-1.200" width="7.200" height="5.600" rx="1.400" fill="${color}"/><path d="M-2-1v-1.700a2 2 0 0 1 4 0V-1" fill="none" stroke-width="${1.500 + grow}"/></g>`;
export const traffic = ({ up, down }) => `<path d="M3.300 13.800l2.500 3.500h-5z" opacity="${lit(up)}"/><path d="M3.300 22.400l2.500-3.500h-5z" opacity="${lit(down)}"/>`;

export function wifi({ link = 'ok', level = 3, gen = 0, up = false, down = false, locked = false }, size = 24) {
  const width = 30;
  if (link === 'off') return frame(width, slashed(fan(3), 3), size);
  if (link === 'none') return frame(width, fan(0), size);
  if (link === 'busy') return frame(width, `<g class="searching">${fan(1)}</g>`, size);
  if (link === 'noweb') return frame(width, withBadge(fan(level), ...exclaim(25.500)), size);
  if (locked) return frame(width, withBadge(fan(level), LOCK('currentColor', 0), LOCK('#000', 3)), size);
  const generation = gen ? `<text x="26.600" y="22.400" text-anchor="middle" font-size="10" font-weight="600">${gen}</text>` : '';
  return frame(width, `${fan(level)}<g fill="currentColor">${up || down ? traffic({ up, down }) : ''}${generation}</g>`, size);
}

const PLUG = '<path fill-rule="evenodd" d="M5 3h14a2.500 2.500 0 0 1 2.500 2.500v9A2.500 2.500 0 0 1 19 17h-1.500v2.500A1.500 1.500 0 0 1 16 21H8a1.500 1.500 0 0 1-1.500-1.500V17H5a2.500 2.500 0 0 1-2.500-2.500v-9A2.500 2.500 0 0 1 5 3zM6.900 6v5h1.700V6zm2.850 0v5h1.700V6zm2.850 0v5h1.700V6zm2.850 0v5h1.700V6z" fill="currentColor"/>';
export function lan({ link = 'ok' }, size = 24) {
  if (link === 'noweb') return frame(26, withBadge(PLUG, ...exclaim(22.500)), size);
  if (link === 'none' || link === 'off') return frame(24, slashed(PLUG), size);
  return frame(24, PLUG, size);
}

const RUNE = '<path d="M6.800 7.600 17.200 16.400 12 21.200V2.800l5.200 4.800L6.800 16.400" fill="none" stroke="currentColor" stroke-width="2.400" stroke-linecap="round" stroke-linejoin="round"/>';
const diamond = (x, step) => `<rect class="band b${step}" x="${x - 1.700}" y="10.300" width="3.400" height="3.400" rx=".8" transform="rotate(45 ${x} 12)" fill="currentColor"/>`;
export function bluetooth(mode, size = 24) {
  if (mode === 'off') return frame(24, slashed(RUNE), size);
  const dots = mode === 'on' ? '' : diamond(3.600, 2) + diamond(20.400, 3);
  return frame(24, mode === 'scan' ? `${RUNE}<g class="searching">${dots}</g>` : RUNE + dots, size);
}

const SPEAKER = '<path d="M3.200 9.800h3.300l4.700-4v12.400l-4.700-4H3.200z" fill="currentColor" stroke="currentColor" stroke-width="2.200" stroke-linejoin="round"/>';
const wave = (path, on) => `<path d="${path}" fill="none" stroke="currentColor" stroke-width="2.400" stroke-linecap="round" opacity="${lit(on)}"/>`;
export const HEADPHONES = '<path d="M4 15v-2.500a8 8 0 0 1 16 0V15" fill="none" stroke="currentColor" stroke-width="2.400" stroke-linecap="round"/><rect x="2.600" y="13" width="5.400" height="8" rx="2.300" fill="currentColor"/><rect x="16" y="13" width="5.400" height="8" rx="2.300" fill="currentColor"/>';
export function sound({ volume, muted, output }, size = 24) {
  const silent = muted || volume === 0;
  if (output === 'headphones') return frame(24, silent ? slashed(HEADPHONES) : HEADPHONES, size);
  if (silent) return frame(24, `${SPEAKER}<path d="m16 9.200 5.600 5.600M21.600 9.200 16 14.800" stroke="currentColor" stroke-width="2.400" stroke-linecap="round"/>`, size);
  return frame(24, SPEAKER + wave('M15.300 9a4.200 4.200 0 0 1 0 6', volume > 5) + wave('M18.600 5.800a8.800 8.800 0 0 1 0 12.400', volume > 50), size);
}

/* Battery: the empty part is bright enough that one dark number stays readable across the fill edge. */
const CELL = { x: 1, y: 2.500, width: 35, height: 19 };
const CELL_REST = 0.5;
const BOLT = 'M31.600 5.400l-5 7.400h3.400l-1.200 5.800 5.200-7.600h-3.500z';
export function battery({ charge, plugged = false, saver = false }, size = 24) {
  const id = `cell${ids++}`;
  const color = plugged ? GOOD : charge <= LOW_CHARGE ? LOW : saver ? SAVE : 'currentColor';
  const body = `<rect x="${CELL.x}" y="${CELL.y}" width="${CELL.width}" height="${CELL.height}" rx="6.500"`;
  return frame(41, `<clipPath id="${id}">${body}/></clipPath>${body} fill="currentColor" opacity="${CELL_REST}"/>
    <path d="M37.500 8.500a3.500 3.500 0 0 1 0 7z" fill="currentColor" stroke="currentColor" stroke-width="1" stroke-linejoin="round" opacity="${charge === 100 ? 1 : CELL_REST}"/>
    <rect x="0" y="0" width="${CELL.x + (CELL.width * charge) / 100}" height="24" fill="${color}" clip-path="url(#${id})"/>
    <g fill="#0a1222"><text x="${plugged ? 14.500 : 18.500}" y="17.500" text-anchor="middle" font-size="${charge === 100 ? 14 : 15.500}" font-weight="600">${charge}</text>${plugged ? `<path d="${BOLT}"/>` : ''}</g>`, size);
}

export const solid = (path) => `<path fill-rule="evenodd" d="${path}" fill="currentColor"/>`;
const BELL = solid('M12 2.500a6.200 6.200 0 0 0-6.200 6.200c0 4.300-1.300 6-2.200 7-.7.800-.2 1.800.8 1.800h15.200c1 0 1.500-1 .8-1.800-.9-1-2.200-2.700-2.200-7A6.200 6.200 0 0 0 12 2.500zM9 19.200h6a3 3 0 0 1-6 0z');
const MIC = '<rect x="8" y="2.500" width="8" height="12" rx="4" fill="currentColor"/><path d="M4.800 11.500a7.200 7.200 0 0 0 14.400 0M12 18.700v2.500" fill="none" stroke="currentColor" stroke-width="2.300" stroke-linecap="round"/>';
const CAMERA = solid('M5 5.500h8.500A2.500 2.500 0 0 1 16 8v8a2.500 2.500 0 0 1-2.500 2.500H5A2.500 2.500 0 0 1 2.500 16V8A2.500 2.500 0 0 1 5 5.500zM17.500 10.200l3-2.200c.6-.4 1.300 0 1.300.7v6.600c0 .7-.7 1.100-1.300.7l-3-2.200z');
const live = (shape) => withBadge(shape, `<circle cx="19.500" cy="4.800" r="3.300" fill="${WARN}"/>`, '<circle cx="19.500" cy="4.800" r="5.200" fill="#000"/>');

const PLAIN = {
  dnd: slashed(BELL),
  bell: BELL,
  mic: MIC,
  micOff: slashed(MIC),
  micLive: live(MIC),
  cameraLive: live(CAMERA),
  vpn: solid('M12 2.200 20 5v6.200c0 4.900-3.200 8.400-8 10.600-4.800-2.200-8-5.700-8-10.600V5zM12 7.600a2.400 2.400 0 0 0-1.200 4.500l-.7 3.700h3.800l-.7-3.700A2.400 2.400 0 0 0 12 7.600z'),
  update: solid('M12 2.200a9.800 9.800 0 1 1 0 19.600 9.800 9.800 0 0 1 0-19.600zm-1.300 4.600v5.700L8.500 10.400l-1.800 1.800L12 17.400l5.300-5.200-1.800-1.800-2.200 2.100V6.800z'),
  night: solid('M20.800 14.600A9.300 9.300 0 0 1 9.400 3.200a.8.8 0 0 0-1.100-.9 10.200 10.200 0 1 0 13.400 13.400.8.800 0 0 0-.9-1.100z'),
  leaf: solid('M20.500 3.200C10.500 3 4.500 7 4.500 13.200c0 1.500.4 2.800 1.100 3.900C7.300 13.400 10 11 14 9.300c-3.600 2.600-6.500 6-8.200 10.700-.3.900.2 1.500.9 1.600.6.100 1.100-.2 1.400-.9l.9-2.200c.9.3 1.900.5 2.900.5 6.300 0 9.500-6 9.300-15.100a.7.700 0 0 0-.7-.7z'),
  dark: solid('M12 2.200a9.800 9.800 0 1 1 0 19.600 9.800 9.800 0 0 1 0-19.600zm0 2.600v14.400a7.200 7.200 0 0 0 0-14.400z'),
  grid: '<rect x="2.500" y="3.500" width="10" height="17" rx="2.500" fill="currentColor"/><rect x="14.500" y="3.500" width="7" height="7.500" rx="2.200" fill="currentColor"/><rect x="14.500" y="13" width="7" height="7.500" rx="2.200" fill="currentColor"/>',
  plane: solid('M12 1.800c1.100 0 1.800 1.300 1.800 2.800v4.500l7.500 4.700v2.400l-7.500-2.300v4.300l2.200 1.700v1.900L12 20.700l-4 1.100v-1.900l2.200-1.700v-4.300l-7.500 2.300v-2.400l7.500-4.700V4.600c0-1.500.7-2.800 1.800-2.800z'),
  snip: '<path d="M3.500 8.500V6A2.500 2.500 0 0 1 6 3.500h2.500M15.500 3.500H18A2.500 2.500 0 0 1 20.500 6v2.500M20.500 15.500V18a2.500 2.500 0 0 1-2.500 2.500h-2.500M8.500 20.500H6A2.500 2.500 0 0 1 3.500 18v-2.500" fill="none" stroke="currentColor" stroke-width="2.400" stroke-linecap="round"/><circle cx="12" cy="12" r="4" fill="currentColor"/>',
  sun: '<circle cx="12" cy="12" r="4.600" fill="currentColor"/><path d="M12 2.300v1.400M12 20.300v1.400M2.300 12h1.400M20.300 12h1.400M5.100 5.100l1 1M17.900 17.900l1 1M18.900 5.100l-1 1M6.100 17.900l-1 1" stroke="currentColor" stroke-width="2.400" stroke-linecap="round"/>',
  previous: solid('M5 5h2.600v14H5zM19 6.200v11.600c0 .8-.9 1.200-1.500.8L9 12.800a1 1 0 0 1 0-1.600l8.500-5.800c.6-.4 1.500 0 1.500.8z'),
  next: solid('M16.400 5H19v14h-2.600zM5 6.200v11.600c0 .8.9 1.200 1.500.8l8.500-5.800a1 1 0 0 0 0-1.600L6.500 5.400C5.900 5 5 5.400 5 6.200z'),
  pause: '<rect x="5.500" y="4" width="4.600" height="16" rx="1.600" fill="currentColor"/><rect x="13.900" y="4" width="4.600" height="16" rx="1.600" fill="currentColor"/>',
  gear: solid('M10.300 2.200h3.400l.6 2.700 1.700.7 2.300-1.500 2.400 2.400-1.500 2.300.7 1.700 2.700.6v3.400l-2.700.6-.7 1.700 1.500 2.300-2.400 2.400-2.300-1.500-1.700.7-.6 2.700h-3.400l-.6-2.700-1.700-.7-2.300 1.500-2.400-2.400 1.500-2.300-.7-1.700-2.700-.6v-3.400l2.700-.6.7-1.700-1.500-2.300 2.400-2.400L8 5.600l1.700-.7zM12 8.600a3.400 3.400 0 1 0 0 6.800 3.400 3.400 0 0 0 0-6.800z'),
  play: solid('M6.500 5v14c0 1 1.100 1.600 2 1l11-7c.8-.5.8-1.500 0-2l-11-7c-.9-.6-2 0-2 1z'),
};
export const plain = (name, size = 24) => frame(24, PLAIN[name], size);
