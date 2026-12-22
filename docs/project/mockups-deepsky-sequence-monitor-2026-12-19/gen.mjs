// Generates the static pages of this folder: node gen.mjs  (no dependencies; the pages themselves need no server).
import fs from 'node:fs'
let seed = 7
const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647 }
const SIZES = { tablet: [1180, 820], laptop: [1440, 900] }

const rail = (cur) => ['Plan|\u25CE', 'Frame|\u25AD', 'Sequence|\u2630', 'Monitor|\u25B6', 'Review|\u25A4', 'Equipment|\u2699', 'Logs|\u2261']
  .map((x) => { const [n, g] = x.split('|'); return `<div class="${n === cur ? 'cur' : ''}"><i>${g}</i>${n}</div>` }).join('')
const shell = (size, cur, inner, title) => `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=${SIZES[size][0]}"><title>${title}</title>
<link rel="stylesheet" href="mock.css"><script>{const q=new URLSearchParams(location.search).get('theme');if(q)document.documentElement.dataset.theme=q}</script>
<body class="${size}"><div class="shell">
<div class="hdr"><b>SkyCtl</b><span class="pill">Deep sky</span><span class="pill">Scope 1 &middot; connected</span><span class="sp"></span><span class="pill">22:48 local</span><button aria-label="Settings">\u2699</button></div>
<div class="body"><nav class="rail" aria-label="Workspaces">${rail(cur)}</nav><div class="main" style="padding:8px;gap:8px">${inner}</div></div>
<div class="stat"><span class="ok">\u25CF Sequence running</span><span>Guiding 0.62&Prime; RMS</span><span>Disk 412 GB free</span><span>Moon 38&deg; away, 21% lit</span><span class="sp"></span><span>The box keeps running if this page closes</span></div>
</div></body></html>`

// ---- the stand-in sky map (viewBox 1000 x 640, sliced to the box)
function sky(opts = {}) {
  seed = 11
  let s = `<svg viewBox="0 0 1000 640" preserveAspectRatio="xMidYMid slice" aria-label="Sky map, stand-in"><defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0a1122"/><stop offset="1" stop-color="#04060c"/></linearGradient><radialGradient id="mw" cx=".5" cy=".5" r=".5"><stop offset="0" stop-color="#26335a" stop-opacity=".55"/><stop offset="1" stop-color="#26335a" stop-opacity="0"/></radialGradient></defs><rect width="1000" height="640" fill="url(#g)"/>`
  s += `<ellipse cx="420" cy="260" rx="520" ry="110" fill="url(#mw)" transform="rotate(-24 420 260)"/>`
  for (let i = 1; i < 6; i++) s += `<ellipse cx="500" cy="900" rx="${180 + i * 150}" ry="${300 + i * 110}" fill="none" stroke="#51648f" stroke-width="1" opacity=".35"/>`
  for (let i = 0; i < 9; i++) s += `<line x1="${i * 125 - 60}" y1="0" x2="${500 + (i - 4) * 80}" y2="640" stroke="#51648f" stroke-width="1" opacity=".25"/>`
  for (let i = 0; i < 420; i++) { const m = rnd(); s += `<circle cx="${(rnd() * 1000).toFixed(0)}" cy="${(rnd() * 640).toFixed(0)}" r="${(0.5 + m * m * 2.2).toFixed(1)}" fill="#fff" opacity="${(0.35 + m * 0.6).toFixed(2)}"/>` }
  s += `<path d="M0 560 L180 585 L380 570 L560 600 L760 575 L1000 595 L1000 640 L0 640Z" fill="#171310" stroke="#6d5b4c"/>`
  s += `<line x1="500" y1="0" x2="500" y2="580" stroke="#8fb3ff" stroke-dasharray="4 6" opacity=".5"/><text x="506" y="22" fill="#b4c0dc" font-size="14">meridian</text>`
  // plan path and targets
  const T = [[250, 190, 'NGC 7000', 1], [620, 300, 'M 31', 2], [820, 450, 'NGC 1499', 3]]
  s += `<polyline points="250,190 620,300 820,450" fill="none" stroke="#5fd8ee" stroke-width="2" stroke-dasharray="8 6"/>`
  for (const [x, y, n, k] of T) s += `<circle cx="${x}" cy="${y}" r="16" fill="none" stroke="#8fb3ff" stroke-width="2"/><circle cx="${x - 24}" cy="${y - 24}" r="12" fill="#F2652A"/><text x="${x - 24}" y="${y - 19}" text-anchor="middle" font-size="14" font-weight="700" fill="#0E0C0B">${k}</text><text x="${x + 24}" y="${y + 6}" font-size="17" fill="#fff" font-weight="600">${n}</text>`
  s += `<circle cx="140" cy="430" r="14" fill="#ffe9b0"/><text x="162" y="436" fill="#ffe9b0" font-size="15">Moon</text>`
  s += `<text x="40" y="545" fill="#b4c0dc" font-size="14">Cygnus</text><text x="470" y="120" fill="#b4c0dc" font-size="14">Andromeda</text><text x="860" y="380" fill="#b4c0dc" font-size="14">Perseus</text>`
  // framing rectangle on the selected target (M 31), rotated
  s += `<g transform="rotate(-18 620 300)"><rect x="520" y="248" width="200" height="104" fill="#F2652A" fill-opacity=".10" stroke="#F2652A" stroke-width="3"/><line x1="610" y1="300" x2="630" y2="300" stroke="#fff"/><line x1="620" y1="290" x2="620" y2="310" stroke="#fff"/><text x="526" y="242" fill="#F2652A" font-size="14" font-weight="700">1.8&deg; x 1.2&deg;</text></g>`
  return s + `</svg>`
}

// ---- the plan: 3 targets, filters, counts
const PLAN = [
  { n: 1, name: 'NGC 7000 North America', win: '19:50 - 22:35', alt: '62 to 41 deg', f: [['Ha 5 nm', '36 x 300 s', 36, 36], ['OIII 3 nm', '36 x 300 s', 36, 36]], trg: ['Dither every 3', 'Autofocus every 1 \u00B0C'], done: true },
  { n: 2, name: 'M 31 Andromeda Galaxy', win: '22:35 - 01:20', alt: '71 to 38 deg', cur: true, f: [['L', '36 x 120 s', 14, 36], ['R', '12 x 120 s', 0, 12], ['G', '12 x 120 s', 0, 12], ['B', '12 x 120 s', 0, 12]], trg: ['Dither every 3', 'Autofocus every 1 \u00B0C', 'Stop below 35 deg'] },
  { n: 3, name: 'NGC 1499 California', win: '01:20 - 04:10', alt: '48 to 63 deg', f: [['Ha 5 nm', '30 x 300 s', 0, 30]], trg: ['Meridian flip 01:42', 'Autofocus every 1 \u00B0C'] },
]
const bar = (a, b, cur) => `<div class="bar${cur ? ' cur' : ''}"><i style="width:${(100 * a / b).toFixed(0)}%"></i></div>`
function tree(o = {}) {
  return `<div class="tree">` + PLAN.map((t) => `<div class="tg${t.cur ? ' sel' : ''}"><div class="h"><span class="n">${t.n}</span><b>${t.name}</b><span class="sp"></span><span class="t">${t.done ? 'done' : t.cur ? 'running' : 'waiting'} &middot; ${t.win}</span></div>`
    + `<div class="ins" style="${o.cols ? 'grid-template-columns:' + o.cols : ''}${o.narrow ? ';padding-left:12px' : ''}">` + t.f.map(([n, e, a, b]) => `<span class="f">${n}</span><span>${e}</span><span>${a}/${b}</span>${bar(a, b, t.cur && a > 0 && a < b)}`).join('') + `</div>`
    + (o.narrow || (o.trgSel && !t.cur) ? '' : `<div class="trg">${t.trg.map((x) => `<span>${x}</span>`).join('')}<span>Alt ${t.alt}</span></div>`) + `</div>`).join('') + `</div>`
}
const dry = `<div class="card"><h3>Dry run <span class="sp"></span><span class="chip ok">Fits the night</span></h3><div class="kv"><span>Frames</span><span>231 of 231 fit</span><span>Ends</span><span>04:10, dawn 06:42</span><span>Skips</span><span>none (Moon 38&deg; away)</span></div><div style="margin-top:8px"><button class="pri">Start sequence</button></div></div>`
const inspector = `<div class="card"><h3>Inspector: M 31</h3><div class="kv"><span>Target</span><span>00h42m +41&deg;16&prime;</span><span>Framing</span><span>1.8&deg; x 1.2&deg;, rot &minus;18&deg;</span><span>On error</span><span>Retry twice, then skip</span><span>Moon</span><span>stop if closer than 25&deg;</span></div></div>`

// ---- Sequence mockups
const mapChips = (extra = '') => `<div class="ov" style="left:10px;top:10px"><span class="chip">Stars to mag 7</span><span class="chip">Plan path</span><span class="chip">Moon</span>${extra}</div>
<div class="ov" style="right:10px;top:10px"><span class="chip acc">Frame: M 31 &middot; 1.8&deg; x 1.2&deg; &middot; rot &minus;18&deg;</span></div>
<div class="ov" style="right:10px;top:54px;flex-direction:column;align-items:flex-end"><button style="background:var(--map-btn)">Use this framing for target 2</button><button aria-disabled="true" style="background:var(--map-btn)">Rotate to match</button><span class="why" style="background:var(--map-btn);padding:2px 8px;border-radius:6px">Greyed: no rotator is connected</span></div>`
const timeline = `<div class="ov" style="left:10px;right:10px;bottom:10px;background:var(--map-btn);border:1px solid var(--line);border-radius:10px;padding:6px 10px;flex-direction:column;align-items:stretch;gap:2px"><svg viewBox="0 0 600 40" style="position:static;height:38px"><rect x="0" y="6" width="600" height="8" fill="#26335a"/><rect x="0" y="6" width="150" height="8" fill="#51648f"/><rect x="150" y="18" width="150" height="14" rx="3" fill="#62e38f" opacity=".7"/><rect x="300" y="18" width="130" height="14" rx="3" fill="#F2652A"/><rect x="430" y="18" width="150" height="14" rx="3" fill="#5fd8ee" opacity=".7"/><line x1="320" y1="0" x2="320" y2="40" stroke="#fff"/><text x="326" y="12" font-size="9" fill="#fff">now</text></svg><div class="why" style="display:flex;justify-content:space-between"><span>Dusk 18:12</span><span>1 NGC 7000</span><span>2 M 31</span><span>3 NGC 1499</span><span>Dawn 06:42</span></div></div>`
const mapBox = (extra, id = '') => `<div class="map" ${id}>${sky()}${mapChips(extra)}${timeline}</div>`

function seqA(size) {
  const w = size === 'tablet' ? 330 : 380
  return shell(size, 'Sequence', `${mapBox('')}<div class="card" style="width:${w}px;flex:none;display:flex;flex-direction:column;gap:8px;overflow:hidden"><div class="tabs"><div class="on">Plan</div><div>Inspector</div><div>Dry run</div></div>${tree({ narrow: true, cols: '1fr auto auto 40px' })}<div class="why">3 targets &middot; 231 frames &middot; ends 04:10. Inspector and Dry run are tabs of this panel, so the map keeps the rest.</div><span class="sp"></span><button class="pri">Start sequence</button></div>`, 'Sequence A')
}
function seqB(size, state) {
  const [W, H] = SIZES[size], wide = size === 'laptop'
  const full = state === 'full'
  const toolbar = `<div style="display:flex;gap:8px;align-items:center"><button>+ Target</button><button>+ Instruction</button><span class="sp" style="flex:1"></span>${wide ? '' : '<button>Details</button>'}<button class="pri">Start sequence</button></div>`
  const drawerH = wide ? 330 : 270
  const treeCard = `<div class="card" style="flex:1;min-height:0;overflow:hidden;display:flex;flex-direction:column;gap:8px">${toolbar}${tree({ cols: '1fr auto auto 160px', trgSel: true })}</div>`
  const bar1 = `<div class="sheetbar"><span class="grip" style="width:44px;height:5px;border-radius:3px;background:var(--control-line)"></span><b style="font-size:13px">Sky map</b><span class="why">Frame: M 31 &middot; 1.8&deg; x 1.2&deg;</span><span style="flex:1"></span><button>Collapse \u25BE</button><button class="on">Full map \u2922</button></div>`
  const right = wide ? `<div class="col" style="width:300px;flex:none">${inspector}${dry}</div>` : ''
  if (full) {
    return shell(size, 'Sequence', `<div class="col" style="flex:1"><div class="sheetbar" style="border-radius:var(--radius)"><b style="font-size:13px">Sky map, full</b><span style="flex:1"></span><button class="on">Back to plan \u2921</button></div><div class="map" style="flex:1">${sky()}${mapChips('')}<div class="ov" style="left:10px;bottom:10px;right:10px;justify-content:center"><span class="chip">1 NGC 7000 &middot; done</span><span class="chip acc">2 M 31 &middot; 14/36 L</span><span class="chip">3 NGC 1499 &middot; 0/30</span><span class="chip">Start sequence is on the plan view</span></div></div></div>`, 'Sequence B full map')
  }
  return shell(size, 'Sequence', `<div class="col" style="flex:1">${treeCard}<div style="height:${drawerH}px;flex:none;display:flex;flex-direction:column">${bar1}<div class="map" style="flex:1;border-radius:0 0 var(--radius) var(--radius)">${sky()}${mapChips('')}</div></div></div>${right}`, 'Sequence B')
}
function seqC(size, state) {
  const sw = state === 'swapped'
  const treeCard = `<div class="card" id="tr" style="flex:0 0 42%;min-width:0;overflow:hidden;display:flex;flex-direction:column;gap:8px"><div style="display:flex;gap:8px"><button>+ Target</button><button>Details</button><span style="flex:1"></span><button class="pri">Start sequence</button></div>${tree({ narrow: true, cols: '1fr auto auto 40px' })}<div class="why">Inspector and Dry run open as a sheet over this side (Details).</div></div>`
  const divider = `<div class="divider" id="dv" role="separator" aria-orientation="vertical" aria-label="Drag to resize"><div class="grip"></div><button id="sw" aria-label="Swap sides">\u21C4</button><button aria-label="Map only" title="Map only">\u25A3</button></div>`
  const mapc = `<div style="flex:1;min-width:0;display:flex">${mapBox('')}</div>`
  const js = `<script>{const t=document.getElementById('tr'),d=document.getElementById('dv'),m=t.parentNode;let on=false;d.onpointerdown=e=>{if(e.target.closest('button'))return;on=true;d.setPointerCapture(e.pointerId)};d.onpointermove=e=>{if(!on)return;const r=m.getBoundingClientRect(),sw=m.dataset.sw==='1';let p=((sw?r.right-e.clientX:e.clientX-r.left)/r.width)*100;p=Math.max(25,Math.min(75,p));t.style.flex='0 0 '+p+'%'};d.onpointerup=()=>on=false;document.getElementById('sw').onclick=()=>{m.dataset.sw=m.dataset.sw==='1'?'0':'1';m.style.flexDirection=m.dataset.sw==='1'?'row-reverse':'row'}}</script>`
  const inner = `<div data-sw="${sw ? 1 : 0}" style="flex:1;min-width:0;display:flex;flex-direction:${sw ? 'row-reverse' : 'row'};position:relative">${treeCard}${divider}${mapc}</div>`
  return shell(size, 'Sequence', inner, 'Sequence C').replace('</body>', js + '</body>')
}

// ---- Monitor
function frameSvg(o = {}) {
  seed = 23
  let s = `<svg viewBox="0 0 900 600" preserveAspectRatio="xMidYMid slice" aria-label="Camera picture, stand-in"><defs><radialGradient id="n" cx=".5" cy=".5" r=".5"><stop offset="0" stop-color="#e8e2f0" stop-opacity=".9"/><stop offset=".25" stop-color="#8a8fc8" stop-opacity=".55"/><stop offset="1" stop-color="#101428" stop-opacity="0"/></radialGradient></defs><rect width="900" height="600" fill="#05060b"/>`
  if (!o.live) s += `<ellipse cx="450" cy="300" rx="330" ry="120" fill="url(#n)" transform="rotate(-35 450 300)"/>`
  const N = o.live ? 90 : 260
  for (let i = 0; i < N; i++) { const m = rnd(); s += `<circle cx="${(rnd() * 900).toFixed(0)}" cy="${(rnd() * 600).toFixed(0)}" r="${(0.7 + m * m * (o.live ? 4 : 3.2)).toFixed(1)}" fill="#fff" opacity="${(0.4 + m * 0.6).toFixed(2)}"/>` }
  if (o.focus) { for (const [x, y, h] of [[210, 160, '2.3'], [640, 120, '2.1'], [720, 430, '2.2'], [330, 470, '2.0']]) s += `<rect x="${x - 34}" y="${y - 34}" width="68" height="68" fill="none" stroke="#5fd8ee" stroke-width="2.5"/><text x="${x - 34}" y="${y - 41}" fill="#5fd8ee" font-size="17" font-weight="700">HFR ${h}</text>` }
  return s + `</svg>`
}
const hist = `<div class="ov" style="right:10px;bottom:10px"><span class="chip"><svg viewBox="0 0 80 24" style="position:static;width:80px;height:24px"><polyline points="0,24 6,6 14,2 26,10 44,20 80,23" fill="none" stroke="var(--fg)" stroke-width="2"/></svg>Histogram</span></div>`
const statsChip = (n) => `<span class="chip">HFR 2.1 px</span><span class="chip">${n} stars</span><span class="chip">Sensor \u221210 \u00B0C</span>`
function gGraph() {
  seed = 5; let a = '', b = ''
  for (let i = 0; i < 60; i++) { a += `${i * 5},${(45 + Math.sin(i / 4) * 12 + (rnd() - .5) * 14).toFixed(0)} `; b += `${i * 5},${(45 + (rnd() - .5) * 20).toFixed(0)} ` }
  return `<svg viewBox="0 0 300 90" class="guide" style="position:static"><line x1="0" y1="45" x2="300" y2="45" stroke="var(--line)"/><polyline points="${a}" fill="none" stroke="var(--info)" stroke-width="1.6"/><polyline points="${b}" fill="none" stroke="var(--warn)" stroke-width="1.6" stroke-dasharray="4 3"/></svg>`
}
const runState = (paused) => `<div class="card"><h3>Run state <span class="sp"></span><span class="chip ${paused ? 'warn' : 'ok'}">${paused ? 'Paused by you' : 'Running'}</span></h3><div class="kv"><span>Target</span><span>2 M 31, L 14/36</span><span>Frame</span><span>${paused ? 'waiting' : '15 exposing, 74/120 s'}</span><span>Next</span><span>Autofocus in 18 min</span><span>Target ends</span><span>01:20</span></div><div class="mini" style="margin-top:8px"><button>${paused ? 'Resume' : 'Pause'}</button><button>Skip target</button><button>Abort&hellip;</button></div></div>`
const guiding = `<div class="card"><h3>Guiding <span class="sp"></span><span class="chip ok">Locked</span></h3>${gGraph()}<div class="kv"><span>RMS</span><span>0.62&Prime; (RA 0.48, Dec 0.39)</span></div><div class="mini" style="margin-top:6px"><button>Pause guiding</button><button>Dither now</button></div></div>`
const flip = `<div class="card"><h3>Meridian flip</h3><div class="kv"><span>Next</span><span>target 3 at 01:42</span><span>Window</span><span>01:42 - 02:12</span></div></div>`
const hfrHist = `<div class="card"><h3>Image history</h3><svg viewBox="0 0 300 50" style="position:static;width:100%;height:50px"><polyline points="0,30 30,24 60,26 90,20 120,22 150,15 180,28 210,20 240,18 270,19 300,17" fill="none" stroke="var(--ok)" stroke-width="2"/><line x1="150" y1="0" x2="150" y2="50" stroke="var(--accent)" stroke-dasharray="3 3"/></svg><div class="why">HFR per frame; dashed = autofocus at 22:10</div></div>`
const rightCol = (size, paused) => `<div class="col" style="width:${size === 'tablet' ? 310 : 360}px;flex:none;overflow:hidden">${runState(paused)}${guiding}${size === 'laptop' ? flip + hfrHist : hfrHist}</div>`
const segUI = (items, why) => `<div class="ov" style="left:10px;top:10px;flex-direction:column;align-items:flex-start"><div class="seg">${items.map(([t, on, dis]) => `<button class="${on ? 'on' : ''}" ${dis ? 'aria-disabled="true"' : ''}>${t}</button>`).join('')}</div>${why ? `<span class="why" style="background:var(--map-btn);padding:2px 8px;border-radius:6px">${why}</span>` : ''}</div>`
const progress = (txt) => `<div class="ov" style="left:10px;bottom:10px"><span class="chip acc">${txt}</span></div>`

function monA(size, state) {
  const live = state === 'live'
  const seg = live ? segUI([['Live (short frames)', true], ['Single exposure', false]], 'Live is on: the sequence waits and picks up at frame 15')
    : segUI([['Live (short frames)', false, true], ['Single exposure', true]], 'Greyed: a frame is exposing (46 s left); Live can start after it')
  const chips = live ? `<span class="chip">Live &middot; 1 s &middot; gain 120</span><span class="chip warn">Sequence is waiting</span>` : `<span class="chip">Frame 14/36 &middot; L &middot; 120 s</span>${statsChip(412)}`
  const pic = `<div class="pic">${frameSvg({ live })}${seg}<div class="ov tr" style="right:10px;top:10px">${chips}</div>${hist}${live ? progress('Live settings are separate from the plan (120 s stays)') : progress('Exposing frame 15: 74/120 s')}</div>`
  const hist2 = size === 'laptop' ? '' : ''
  return shell(size, 'Monitor', `${pic}${rightCol(size, live)}`, 'Monitor A ' + state)
}
function monB(size, state) {
  const f = state === 'focus'
  const seg = `<div class="ov" style="left:10px;top:10px;flex-direction:column;align-items:flex-start"><div class="seg"><button class="on">Single exposure</button><button class="${f ? 'on' : ''}" ${f ? '' : 'aria-disabled="true"'}>Focus assist ${f ? 'on' : 'off'}</button></div>${f ? '<span class="why" style="background:var(--map-btn);padding:2px 8px;border-radius:6px">Sequence is paused; 2 s test frames in a loop</span>' : '<span class="why" style="background:var(--map-btn);padding:2px 8px;border-radius:6px">Greyed: a sequence is exposing. Pause it to use Focus assist</span>'}</div>`
  const chips = f ? `<span class="chip ok">Focus loop &middot; 2 s &middot; 0.5 fps</span><span class="chip">HFR 2.1 px (best 2.0)</span>` : `<span class="chip">Frame 14/36 &middot; L &middot; 120 s</span>${statsChip(412)}`
  const meter = f ? `<div class="ov" style="left:10px;bottom:10px;right:200px"><span class="chip" style="flex:1;justify-content:space-between">HFR now 2.1 <svg viewBox="0 0 160 20" style="position:static;width:160px;height:20px"><polyline points="0,4 20,8 40,12 60,16 80,14 100,17 120,15 140,17 160,16" fill="none" stroke="var(--ok)" stroke-width="2"/></svg> best 2.0</span></div>` : progress('Exposing frame 15: 74/120 s')
  return shell(size, 'Monitor', `<div class="pic">${frameSvg({ focus: f })}${seg}<div class="ov tr" style="right:10px;top:10px">${chips}</div>${hist}${meter}</div>${rightCol(size, f)}`, 'Monitor B ' + state)
}
function monC(size, state) {
  const f = state === 'focus'
  const seg = `<div class="ov" style="left:10px;top:10px;flex-direction:column;align-items:flex-start"><div class="seg"><button class="on">Follows the sequence</button><button class="${f ? 'on' : ''}">Focus assist ${f ? 'on' : 'off'}</button></div><span class="why" style="background:var(--map-btn);padding:2px 8px;border-radius:6px">${f ? 'Overlay on the last frame: no extra exposure, so the sequence is not disturbed' : 'Shows each frame when it finishes'}</span></div>`
  const chips = `<span class="chip">Last: frame 14/36 &middot; L &middot; 120 s</span>${statsChip(412)}`
  const side = f ? `<div class="ov" style="right:10px;bottom:56px;flex-direction:column;align-items:flex-end"><span class="chip">HFR per frame, last 14 <svg viewBox="0 0 140 20" style="position:static;width:140px;height:20px"><polyline points="0,6 12,8 24,7 36,10 48,9 60,12 72,11 84,14 96,13 108,15 120,14 140,16" fill="none" stroke="var(--warn)" stroke-width="2"/></svg></span><span class="chip warn">Trend up 0.4 px since 22:10: autofocus in 18 min</span><button aria-disabled="true" style="background:var(--map-btn)">Run a focus loop</button><span class="why" style="background:var(--map-btn);padding:2px 8px;border-radius:6px">Greyed: a sequence is exposing</span></div>` : ''
  const prog = `<div class="ov" style="left:10px;bottom:10px;right:10px"><span class="chip acc" style="flex:1;gap:10px">Exposing frame 15 &middot; 74/120 s<span class="bar" style="flex:1"><i style="display:block;height:100%;width:62%;background:var(--accent)"></i></span>New picture in 46 s</span></div>`
  return shell(size, 'Monitor', `<div class="pic">${frameSvg({ focus: f })}${seg}<div class="ov tr" style="right:10px;top:10px">${chips}</div>${side}${prog}</div>${rightCol(size, false)}`, 'Monitor C ' + state)
}

const out = {}
for (const sz of ['tablet', 'laptop']) {
  out[`seq-A-${sz}`] = seqA(sz); out[`seq-B-${sz}`] = seqB(sz, ''); out[`seq-B-${sz}-full`] = seqB(sz, 'full')
  out[`seq-C-${sz}`] = seqC(sz, ''); out[`seq-C-${sz}-swapped`] = seqC(sz, 'swapped')
  out[`mon-A-${sz}-single`] = monA(sz, 'single'); out[`mon-A-${sz}-live`] = monA(sz, 'live')
  out[`mon-B-${sz}-single`] = monB(sz, 'single'); out[`mon-B-${sz}-focus`] = monB(sz, 'focus')
  out[`mon-C-${sz}-follows`] = monC(sz, 'follows'); out[`mon-C-${sz}-focus`] = monC(sz, 'focus')
}
for (const [k, v] of Object.entries(out)) fs.writeFileSync(k + '.html', v)
fs.writeFileSync('pages.json', JSON.stringify(Object.keys(out)))
console.log(Object.keys(out).length + ' pages')
