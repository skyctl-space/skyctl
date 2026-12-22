// Drawn illustrations: one line weight (2), round joins, the page's own colours (ink, a soft fill, the accent)
// and three fixed object colours (the Sun, the Moon, the night). Every drawing is decorative: the words next to it say the same.
const svg = (vb, inner, cls = '') => `<svg class="il${cls ? ' ' + cls : ''}" viewBox="${vb}" aria-hidden="true" focusable="false">${inner}</svg>`;

/* ---------- parts ---------- */
// A refractor on an equatorial mount and tripod, the camera (accent) at the back. Origin: the mount head.
const scope = (x, y, s = 1, angle = 32) => `<g transform="translate(${x} ${y}) scale(${s})">
<path d="M0 28L-34 84M0 28V86M0 28L34 84"/>
<path d="M0 12L28 40"/><circle class="f" cx="30" cy="42" r="7"/>
<rect class="f" x="-11" y="4" width="22" height="26" rx="5"/>
<g transform="rotate(${angle})"><rect class="f" x="-84" y="-15" width="24" height="30" rx="3"/><rect class="f" x="-62" y="-12" width="116" height="24" rx="4"/><rect class="f" x="54" y="-6" width="10" height="12"/><rect class="f a" x="64" y="-11" width="20" height="22" rx="4"/></g></g>`;
const sun = (x, y, r) => `<circle class="s" cx="${x}" cy="${y}" r="${r}"/>`;
// The small computer: a box with vents, a light, and radio waves.
const box = (x, y, s = 1, waves = true) => `<g transform="translate(${x} ${y}) scale(${s})">
<rect class="f" x="-50" y="-30" width="100" height="60" rx="10"/>
<path d="M-30 -12H2M-30 0H2M-30 12H2"/><circle class="af" cx="30" cy="12" r="4"/>
${waves ? '<path class="a" d="M18 -42a17 17 0 0 1 24 0M10 -50a28 28 0 0 1 40 0M2 -58a39 39 0 0 1 56 0"/>' : ''}</g>`;
// A phone showing the target with the tracking ring. kind: 'live' | 'goto' | 'save'
const phone = (x, y, s = 1, kind = 'live') => `<g transform="translate(${x} ${y}) scale(${s})">
<rect class="f" x="-36" y="-76" width="72" height="152" rx="13"/>
<rect class="k" x="-29" y="-64" width="58" height="${kind === 'goto' ? 62 : 92}" rx="4"/>
${kind === 'save'
    ? '<path class="s" d="M-29 28V-8A44 44 0 0 1 22 28Z"/><path class="a" d="M0 44v20M-8 56l8 9 8-9"/>'
    : kind === 'goto'
      ? '<circle class="s" cx="0" cy="-33" r="15"/><rect class="af" x="-26" y="10" width="52" height="20" rx="6"/><path d="M-26 44H26M-26 56H8"/>'
      : '<circle class="s" cx="0" cy="-18" r="19"/><circle class="a d" cx="0" cy="-18" r="26"/><circle class="af" cx="0" cy="52" r="9"/><path d="M-26 52H-16M16 52H26"/>'}
</g>`;
const cloud = (x, y, s = 1) => `<path class="f" transform="translate(${x} ${y}) scale(${s})" d="M-28 14a13 13 0 0 1 2-26a17 17 0 0 1 32-6a13 13 0 0 1 22 10a11 11 0 0 1-2 22Z"/>`;
const arrow = (d) => `<path class="a" d="${d}"/>`;

/* ---------- the general picture (home): three drawn stops; the fourth is a real photograph ---------- */
export const flowArt = {
  scope: svg('0 0 240 190', `${sun(40, 34, 15)}<path class="a d" d="M56 46L72 58"/>${scope(132, 96)}`),
  box: svg('0 0 240 190', `<path d="M0 84C30 84 40 92 70 92M0 124C30 124 40 110 70 110"/>${box(120, 104)}`),
  phone: svg('0 0 240 190', phone(120, 96, 1.1)),
};

/* ---------- how it works: five scenes ---------- */
export const storyArt = {
  setup: svg('0 0 320 220', `${scope(120, 96, 1, 24)}
<path d="M186 136C196 150 196 160 206 164M131 122C150 150 180 172 206 172"/>
${box(232, 168, 0.5, false)}${phone(282, 70, 0.62)}<path class="a d" d="M248 140C256 128 262 118 266 108"/>`),
  point: svg('0 0 320 220', `${sun(50, 40, 18)}${scope(150, 104, 1, 34)}
${arrow('M96 150A70 70 0 0 1 70 96M70 96l-3 13M70 96l11 7')}${phone(272, 110, 0.78, 'goto')}`),
  track: svg('0 0 320 220', `<rect class="k" x="40" y="24" width="240" height="172" rx="10"/>
<circle class="s" cx="160" cy="110" r="54"/><circle class="a d" cx="160" cy="110" r="66"/>
<path class="a" d="M160 30V52M160 168V190M52 110H74M246 110H268"/>${cloud(236, 70, 1.25)}`),
  record: svg('0 0 320 220', `<g><rect class="f" x="52" y="34" width="150" height="104" rx="8"/><rect class="f" x="66" y="48" width="150" height="104" rx="8"/><rect class="k" x="80" y="62" width="150" height="104" rx="8"/>
<circle class="s" cx="155" cy="114" r="30"/><circle class="af" cx="98" cy="80" r="6"/></g>
${arrow('M244 114H270M262 106l8 8-8 8')}<rect class="f" x="278" y="88" width="30" height="52" rx="6"/><path d="M286 100H300M286 110H300"/>`),
  stack: svg('0 0 320 220', `<g><rect class="f" x="18" y="52" width="78" height="62" rx="6"/><rect class="f" x="28" y="64" width="78" height="62" rx="6"/><rect class="f" x="38" y="76" width="78" height="62" rx="6"/><circle class="s" cx="77" cy="107" r="17"/></g>
${arrow('M128 108H152M144 100l8 8-8 8')}
<rect class="k" x="164" y="50" width="96" height="116" rx="8"/><path class="s" d="M164 158V96A84 84 0 0 1 246 158Z"/><path class="a" d="M214 86c8-12 20-12 22-2M196 76c2-8 9-9 11-3"/>
${phone(292, 108, 0.52, 'save')}`),
};

/* ---------- what you need: six small silhouettes ---------- */
export const gearArt = {
  computer: svg('0 0 140 110', box(70, 66, 0.8)),
  camera: svg('0 0 140 110', `<rect class="f a" x="44" y="26" width="58" height="58" rx="14"/><rect class="f" x="26" y="40" width="18" height="30" rx="3"/><circle cx="73" cy="55" r="14"/><path d="M102 55C116 55 118 70 132 70"/>`),
  mount: svg('0 0 140 110', `<path d="M70 52L44 104M70 52V106M70 52L96 104"/><rect class="f" x="58" y="26" width="24" height="30" rx="5"/><rect class="f a" x="40" y="12" width="60" height="14" rx="4"/><path d="M82 40L104 58"/><circle class="f" cx="106" cy="60" r="7"/>`),
  drive: svg('0 0 140 110', `<rect class="f" x="30" y="34" width="70" height="44" rx="8"/><rect class="f" x="100" y="46" width="16" height="20" rx="2"/><path d="M44 50H74M44 62H62"/><circle class="af" cx="86" cy="62" r="3.5"/>`),
  extras: svg('0 0 140 110', `<circle class="f" cx="70" cy="55" r="40"/><circle class="k" cx="70" cy="31" r="9"/><circle class="k a" cx="93" cy="48" r="9"/><circle class="k" cx="84" cy="74" r="9"/><circle class="k" cx="56" cy="74" r="9"/><circle class="k" cx="47" cy="48" r="9"/><circle cx="70" cy="55" r="3"/>`),
  phone: svg('0 0 140 110', phone(70, 56, 0.66)),
};

/* ---------- mode pictures: drawn, on a night tile (the same in every theme) ---------- */
const tile = (inner, label) => `<svg class="tile" viewBox="0 0 200 200" role="img" aria-label="${label}"><rect width="200" height="200" fill="#0B0A0A"/>${inner}</svg>`;
export const modeArt = {
  white: tile(`<circle cx="100" cy="100" r="68" fill="#F6ECCB" stroke="#FFF8E3" stroke-width="2"/>
<g fill="#C9A45C"><ellipse cx="78" cy="84" rx="11" ry="8"/><ellipse cx="96" cy="90" rx="7" ry="5"/><ellipse cx="128" cy="120" rx="8" ry="6"/></g>
<g fill="#3B2A14"><ellipse cx="78" cy="84" rx="5" ry="3.5"/><circle cx="96" cy="90" r="2.6"/><circle cx="128" cy="120" r="3.2"/><circle cx="110" cy="94" r="1.4"/><circle cx="118" cy="128" r="1.3"/></g>`, 'Drawing: the Sun in white light, a pale disc with sunspots'),
  moon: tile(`<circle cx="100" cy="100" r="68" fill="#CDD3DB" stroke="#E9EDF2" stroke-width="2"/>
<g fill="#9AA4B0"><path d="M62 66c16-14 40-12 46 4c5 14-8 24-24 24c-18 0-32-14-22-28Z"/><path d="M112 96c14-6 30 2 30 16c0 12-12 18-24 14c-12-4-16-24-6-30Z"/><ellipse cx="74" cy="120" rx="15" ry="11"/></g>
<g fill="none" stroke="#7F8996" stroke-width="2"><circle cx="96" cy="142" r="9"/><circle cx="130" cy="70" r="6"/><circle cx="58" cy="98" r="4"/><circle cx="120" cy="150" r="4"/></g>
<path d="M100 32a68 68 0 0 1 0 136a96 96 0 0 0 0-136Z" fill="#0B0A0A" opacity=".62"/>`, 'Drawing: the Moon, a little past half, with seas and craters'),
  deep: tile(`<g fill="#EDE8FF"><circle cx="30" cy="38" r="1.6"/><circle cx="166" cy="30" r="2"/><circle cx="178" cy="120" r="1.4"/><circle cx="44" cy="160" r="1.8"/><circle cx="130" cy="176" r="1.3"/><circle cx="70" cy="24" r="1.2"/><circle cx="20" cy="104" r="1.3"/><path d="M150 62l2.4 6.6 6.6 2.4-6.6 2.4-2.4 6.6-2.4-6.600-6.600-2.400 6.600-2.400Z"/></g>
<g transform="rotate(-28 100 104)" fill="none" stroke="#B7A6F0" stroke-width="2" stroke-linecap="round"><ellipse cx="100" cy="104" rx="62" ry="22" stroke-dasharray="1 7"/><ellipse cx="100" cy="104" rx="44" ry="15" stroke-dasharray="14 7"/><ellipse cx="100" cy="104" rx="26" ry="9"/></g><circle cx="100" cy="104" r="6" fill="#EDE8FF"/>`, 'Drawing: a spiral galaxy among stars'),
};

// Small marks used in lists.
export const tick = `<svg class="tk" viewBox="0 0 20 20" aria-hidden="true" focusable="false"><path d="M4 10.500l4 4 8-9"/></svg>`;
export const next = `<svg class="nx" viewBox="0 0 28 28" aria-hidden="true" focusable="false"><path d="M4 14H22M15 7l7 7-7 7"/></svg>`;

/* ---------- why it is different (home): five small drawings; the first reason carries a real screenshot ---------- */
export const diffArt = {
  // the Sun behind a cloud, the outline still where it was
  cloud: svg('0 0 120 90', `${sun(54, 44, 22)}<circle class="a d" cx="54" cy="44" r="30"/>${cloud(78, 56, 0.95)}`),
  // two frames from one recording: the disc, and the same Sun with the disc hidden
  lanes: svg('0 0 120 90', `<rect class="k" x="6" y="17" width="50" height="56" rx="5"/><circle class="s" cx="31" cy="45" r="15"/>
<rect class="k" x="64" y="17" width="50" height="56" rx="5"/><circle cx="89" cy="45" r="15"/><path class="a" d="M76 31c-5-6 0-11 5-7M103 36c7-3 9 4 4 7M97 61c3 7-4 9-7 4"/>`),
  // bursts along a day, a gap, and it carries on to the end
  unattended: svg('0 0 120 90', `<path d="M10 62H42M78 62H110"/><path class="d" d="M48 62H72"/>
<path d="M14 54V38M22 54V30M30 54V38M38 54V34M82 54V34M90 54V30M98 54V38"/><path class="a" d="M52 44a10 10 0 1 1 3 7M52 44v-8M52 44h8"/><path class="a" d="M103 30l6-6 6 6M105 29v9h8v-9" transform="translate(-4 14)"/>`),
  // many frames into one picture, with its grade
  stack: svg('0 0 120 90', `<rect class="f" x="10" y="20" width="44" height="34" rx="4"/><rect class="f" x="16" y="28" width="44" height="34" rx="4"/><rect class="f" x="22" y="36" width="44" height="34" rx="4"/>
<path class="a" d="M72 53h10M78 48l5 5-5 5"/><rect class="k" x="88" y="30" width="26" height="40" rx="4"/><circle class="s" cx="101" cy="46" r="7"/><path class="a" d="M95 62l4 4 8-8"/>`),
  // a tag on every operation: the ones that only read pass, the ones that move wait for you
  ai: svg('0 0 120 90', `<path class="f" d="M14 24h34l14 14-14 14H14Z"/><circle cx="24" cy="38" r="3"/><path class="a" d="M70 38h12M78 33l5 5-5 5"/><path class="a" d="M92 32l5 5 9-10"/>
<path class="f" d="M14 58h34l14 14-14 14H14Z" transform="translate(0 -6)"/><circle cx="24" cy="66" r="3"/><path d="M70 66h10"/><rect class="f" x="90" y="62" width="16" height="12" rx="2"/><path d="M93 62v-4a5 5 0 0 1 10 0v4"/>`),
  // a file as the camera gave it
  raw: svg('0 0 120 90', `<path class="f" d="M34 12h36l16 16v50H34Z"/><path d="M70 12v16h16"/><rect class="k" x="43" y="38" width="34" height="26" rx="3"/><circle class="s" cx="60" cy="51" r="8"/><path class="a" d="M43 71h20"/>`),
  // code, open
  open: svg('0 0 120 90', `<path d="M44 27L24 45l20 18M76 27l20 18-20 18"/><path class="a" d="M67 21L53 69"/>`),
};

/* ---------- what runs on the box: one picture (how it works, for tinkerers) ---------- */
const lab = (x, y, t, anchor = 'middle') => `<text class="t" x="${x}" y="${y}" text-anchor="${anchor}">${t}</text>`;
export const archArt = `<svg class="il arch" viewBox="0 0 480 300" role="img" aria-label="Drawing: the camera and the mount connect to the engine. The engine fills a ring of frames in memory. The drive and the stacker both read that ring. The phone talks to the engine over Wi-Fi.">
<rect class="f" x="14" y="40" width="100" height="46" rx="8"/>${lab(64, 68, 'Camera')}
<rect class="f" x="14" y="136" width="100" height="46" rx="8"/>${lab(64, 164, 'Mount')}
<rect class="f a" x="160" y="52" width="124" height="118" rx="12"/>${lab(222, 106, 'Engine')}<text class="t s2" x="222" y="128" text-anchor="middle">owns both</text>
<path d="M114 63H160M152 56l8 7-8 7"/><path d="M114 159H160M152 152l8 7-8 7M122 152l-8 7 8 7"/>
<circle class="d" cx="358" cy="111" r="34"/><circle cx="358" cy="111" r="20"/>${lab(358, 116, 'ring')}
<path d="M284 111H322M314 104l8 7-8 7"/>
<rect class="f" x="412" y="30" width="56" height="44" rx="8"/>${lab(440, 57, 'Drive')}
<rect class="f" x="396" y="176" width="72" height="44" rx="8"/>${lab(432, 203, 'Stacker')}
<path d="M380 84L410 62M398 62h12v12"/><path d="M380 138L404 172M392 170l12 2 2-12"/>
<rect class="f" x="198" y="214" width="48" height="78" rx="9"/><path d="M212 280H232"/>${lab(256, 258, 'Phone', 'start')}
<path class="a d" d="M222 170V214"/></svg>`;

/* ---------- an eclipse: the Moon on the Sun, the outline still on the Sun ---------- */
export const eclipseArt = tile(`<circle cx="92" cy="104" r="60" fill="#F6ECCB"/><circle cx="128" cy="86" r="60" fill="#0B0A0A" stroke="#5E564F" stroke-width="2"/>
<circle cx="92" cy="104" r="66" fill="none" stroke="#F2A23A" stroke-width="2" stroke-dasharray="2 7" stroke-linecap="round"/>
<g fill="#EDE8FF"><circle cx="24" cy="30" r="1.4"/><circle cx="176" cy="170" r="1.6"/><circle cx="34" cy="178" r="1.2"/></g>`, 'Drawing: the Moon partly across the Sun, with the tracking outline still on the Sun');

/* ---------- the first two minutes: the box, and the phone's setup sheet with its steps ticked ---------- */
export const setupArt = svg('0 0 320 220', `${box(76, 112, 0.8)}<path class="a d" d="M126 100C150 84 170 84 196 96"/>
<g transform="translate(246 110) scale(1.12)"><rect class="f" x="-36" y="-76" width="72" height="152" rx="13"/><rect class="k" x="-29" y="-64" width="58" height="116" rx="4"/>
<path class="a" d="M-22 -48l4 4 7-8M-22 -22l4 4 7-8"/><path d="M-4 -46H22M-4 -20H22M-22 6H22"/><circle class="a" cx="-16" cy="30" r="6"/><path class="a" d="M-16 36v6M-16 36l-6 6h12"/><path d="M-4 28H22"/><rect class="af" x="-24" y="58" width="48" height="10" rx="5"/></g>`);
