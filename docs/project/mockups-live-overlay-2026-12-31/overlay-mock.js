// Live overlay mockups (2026-12-31): draws the proposed layer over the running app's live picture, in SCREEN pixels (12 px text at least), from the tracker's
// disc (/api/status `sun`) and, for the Moon, the features of /api/sky/moon. Injected by shots.mjs with page.evaluate; NOT product code.
// Positions are illustrative: the simulator's Moon is a featureless sphere and its Jupiter has two fixed dots (see README.md).
window.__overlayMock = async function (opts) {
  const NS = 'http://www.w3.org/2000/svg'
  const st = await (await fetch('/api/status')).json()
  const disc = st.sun
  const W = st.camera.width, H = st.camera.height
  const ref = document.querySelector('.live .zoomed svg[viewBox]')
  const m = ref.getScreenCTM()
  const toScreen = (x, y) => [m.a * x + m.c * y + m.e, m.b * x + m.d * y + m.f]
  const pic = document.querySelector('.live').getBoundingClientRect()
  const [cx, cy] = toScreen(disc.pos.x, disc.pos.y)
  const R = disc.radius * m.a
  const phone = window.innerWidth < 600
  const fs = phone ? 12 : 13
  document.getElementById('ovm')?.remove()
  const svg = document.createElementNS(NS, 'svg')
  svg.id = 'ovm'
  svg.setAttribute('style', 'position:fixed;inset:0;width:100vw;height:100vh;pointer-events:none;z-index:50')
  const clip = document.createElementNS(NS, 'clipPath'); clip.id = 'ovm-clip'
  const cr = document.createElementNS(NS, 'rect'); for (const [k, v] of Object.entries({ x: pic.left, y: pic.top, width: pic.width, height: pic.height })) cr.setAttribute(k, v)
  clip.appendChild(cr); svg.appendChild(clip)
  const g = document.createElementNS(NS, 'g'); g.setAttribute('clip-path', 'url(#ovm-clip)'); svg.appendChild(g)
  const el = (tag, attrs, parent = g) => { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v); parent.appendChild(e); return e }
  const boxes = []
  const free = (b) => b.x >= pic.left + 4 && b.x + b.w <= pic.right - 4 && b.y >= pic.top + 4 && b.y + b.h <= pic.bottom - 4 && !boxes.some((o) => b.x < o.x + o.w && b.x + b.w > o.x && b.y < o.y + o.h && b.y + b.h > o.y)
  const text = (x, y, s, anchor, dim, weight = 600) => {
    const t = el('text', { x, y, 'font-size': fs, 'font-weight': weight, 'text-anchor': anchor, 'paint-order': 'stroke', 'stroke-width': 3, style: `fill:var(--fg);stroke:var(--bg);font-family:system-ui`, opacity: dim ? 0.55 : 1 })
    t.textContent = s
    return t
  }
  // a label beside a point: right, left, below, above, the first place that is free; dropped when none is
  const label = (px, py, s, dim, avoidDisc) => {
    const w = s.length * fs * 0.56 + 4, h = fs + 4
    const outward = avoidDisc ? (px >= cx ? 1 : -1) : 1
    const tries = [[outward * 9, 0, outward > 0 ? 'start' : 'end'], [-outward * 9, 0, outward > 0 ? 'end' : 'start'], [0, fs + 6, 'middle'], [0, -fs - 4, 'middle'], [0, 2 * fs + 8, 'middle']]
    for (const [dx, dy, anchor] of tries) {
      const x0 = anchor === 'start' ? px + dx : anchor === 'end' ? px + dx - w : px + dx - w / 2
      const b = { x: x0, y: py + dy - h / 2 - 1, w, h }
      if (!free(b)) continue
      boxes.push(b)
      text(px + dx, py + dy + fs * 0.36, s, anchor, dim)
      return true
    }
    return false
  }

  if (opts.body === 'moon') {
    const a = opts.moon
    const l0 = a.subearth_lon_deg
    const rad = (d) => (d * Math.PI) / 180
    const extra = [['Mare Crisium', 'mare', 17.0, 59.1, 556], ['Mare Tranquillitatis', 'mare', 8.35, 30.83, 873], ['Mare Serenitatis', 'mare', 27.3, 18.4, 674], ['Mare Fecunditatis', 'mare', -7.8, 53.7, 909], ['Mare Nectaris', 'mare', -15.2, 35.5, 339], ['Langrenus', 'crater', -8.9, 61.0, 132], ['Posidonius', 'crater', 31.8, 29.9, 95]]
    const have = new Set(a.features.map((f) => f.name))
    const feats = a.features.map((f) => ({ ...f, term: true })).concat(extra.filter((e) => !have.has(e[0])).map(([name, kind, lat, lon, d]) => ({ name, kind, lat_deg: lat, lon_deg: lon, diameter_km: d, best: false, term: false, sun_alt_deg: 45 })))
    // the terminator's best first, then the maria (so the disc is not named along one line only), then the other terminator features by size
    const rank = (f) => (f.best ? 0 : f.kind === 'mare' ? 1 : 2) * 10000 - f.diameter_km
    feats.sort((p, q) => rank(p) - rank(q))
    const budget = opts.few ? 8 : 20
    let n = 0
    for (const f of feats) {
      if (n >= budget) break
      if (opts.few && !f.best && f.kind !== 'mare' && !(f.term && f.diameter_km >= 90)) continue
      if (f.sun_alt_deg < -1) continue // dark side: no label
      const b = rad(f.lat_deg), dl = rad(f.lon_deg - l0)
      if (Math.cos(b) * Math.cos(dl) <= 0.05) continue // far side or at the very limb
      // north up, selenographic east (Mare Crisium) on the right: the sky as seen, not mirrored
      let x = cx + R * Math.cos(b) * Math.sin(dl), y = cy - R * Math.sin(b)
      // pushed in from the limb: nothing within 4 % of the radius of the edge
      const d = Math.hypot(x - cx, y - cy); if (d > 0.96 * R) { x = cx + ((x - cx) * 0.96 * R) / d; y = cy + ((y - cy) * 0.96 * R) / d }
      const dim = !f.term // lit far from the terminator: flat light, dimmed
      // the marker is a small ring; its place is kept free of other labels
      const mk = { x: x - 4, y: y - 4, w: 8, h: 8 }
      if (!free(mk)) continue
      boxes.push(mk)
      if (!label(x, y, f.name, dim, false)) { boxes.pop(); continue }
      el('circle', { cx: x, cy: y, r: 3, fill: 'none', 'stroke-width': 1.5, style: 'stroke:var(--fg)', opacity: dim ? 0.55 : 1 })
      n++
    }
  } else {
    const r = R
    const moons = opts.moons
    for (const mo of moons) {
      const x = cx + mo.e * r, y = cy + mo.n * r
      const dim = !!opts.assumed
      if (mo.kind === 'clear') {
        el('circle', { cx: x, cy: y, r: 7, fill: 'none', 'stroke-width': 1.4, style: 'stroke:var(--fg)', opacity: dim ? 0.55 : 1 })
        label(x, y + 14, mo.name, dim, true)
      } else if (mo.kind === 'transit') {
        el('circle', { cx: x, cy: y, r: 5, fill: 'none', 'stroke-width': 1.4, style: 'stroke:var(--fg)', opacity: dim ? 0.55 : 1 })
        el('line', { x1: x, y1: y + 5, x2: x + 0, y2: cy + r + 18, 'stroke-width': 1, style: 'stroke:var(--fg)', opacity: 0.8 })
        label(x, cy + r + 28, opts.t.transit.replace('{name}', mo.name), dim, false)
      } else if (mo.kind === 'shadow') {
        el('circle', { cx: x, cy: y, r: 3.5, 'stroke-width': 1.2, style: 'fill:var(--bg);stroke:var(--fg)' })
        el('line', { x1: x, y1: y - 4, x2: x, y2: cy - r - 16, 'stroke-width': 1, style: 'stroke:var(--fg)', opacity: 0.8 })
        label(x, cy - r - 24, opts.t.shadow.replace('{name}', mo.name), dim, false)
      } else if (mo.kind === 'outside') {
        // an arrow on the picture's edge toward it, and its name and distance inside
        const ux = mo.e > 0 ? 1 : -1
        const s2 = opts.t.outside.replace('{name}', mo.name).replace('{radii}', String(Math.round(Math.hypot(mo.e, mo.n))))
        const w = s2.length * fs * 0.56 + 4, ax = ux > 0 ? pic.right - 16 : pic.left + 16
        let ay = cy + mo.n * r
        // the arrow keeps to the edge; it and its name move down a line while they would cover another label
        const boxOf = (yy) => ({ x: ux > 0 ? ax - 14 - w : ax - 8, y: yy - fs / 2 - 3, w: w + 22, h: fs + 6 })
        while (!free(boxOf(ay)) && ay < pic.bottom - 30) ay += fs + 6
        boxes.push(boxOf(ay))
        el('path', { d: `M${ax + ux * 8} ${ay}L${ax - ux * 4} ${ay - 7}L${ax - ux * 4} ${ay + 7}Z`, style: 'fill:var(--fg)', opacity: dim ? 0.55 : 1 })
        text(ax - ux * 14, ay + fs * 0.36, s2, ux > 0 ? 'end' : 'start', dim)
      }
    }
  }
  document.body.appendChild(svg)
  // chips and the card, in the app's own classes
  document.getElementById('ovm-chips')?.remove()
  const holder = document.createElement('div'); holder.id = 'ovm-chips'
  holder.setAttribute('style', `position:fixed;left:${pic.left + 10}px;top:${pic.bottom - (phone ? 56 : 60)}px;display:flex;gap:8px;z-index:51;flex-wrap:wrap;max-width:${pic.width - 20}px`)
  for (const c of opts.chips || []) {
    const d = document.createElement('div'); d.className = 'chip ' + (c.tone || 'info'); const i = document.createElement('i'); d.appendChild(i); d.appendChild(document.createTextNode(c.text)); holder.appendChild(d)
  }
  document.body.appendChild(holder)
  if (opts.card) {
    document.getElementById('ovm-card')?.remove()
    const card = document.createElement('div'); card.id = 'ovm-card'
    // on a phone the card sits in the panel under the picture (the picture stays whole: the person compares it with the moons); on a desktop over the picture's foot
    const where = phone ? `left:8px;right:8px;top:${pic.bottom + 118}px` : `left:${pic.left + 10}px;right:${window.innerWidth - pic.right + 10}px;bottom:${window.innerHeight - pic.bottom + 10}px`
    card.setAttribute('style', `position:fixed;${where};z-index:52;box-shadow:0 8px 24px rgba(0,0,0,.5);background:var(--surface);border:1.5px solid var(--line);border-radius:12px;padding:10px 12px;font-family:system-ui;color:var(--fg);display:flex;gap:14px;align-items:center`)
    const comp = document.createElementNS(NS, 'svg'); const cs = phone ? '64' : '96'; comp.setAttribute('width', cs); comp.setAttribute('height', cs); comp.setAttribute('viewBox', '-50 -50 100 100')
    el('circle', { r: 44, fill: 'none', 'stroke-width': 2, style: 'stroke:var(--control-line)' }, comp)
    const rot = document.createElementNS(NS, 'g'); rot.setAttribute('transform', `rotate(${opts.card.north})`); comp.appendChild(rot)
    el('path', { d: 'M0 -44L8 -26L-8 -26Z', style: 'fill:var(--accent)' }, rot)
    const nt = el('text', { y: -8, 'text-anchor': 'middle', 'font-size': 16, 'font-weight': 800, style: 'fill:var(--fg)' }, rot); nt.textContent = 'N'
    el('circle', { r: 3, style: 'fill:var(--fg)' }, comp)
    card.appendChild(comp)
    const tx = document.createElement('div'); tx.setAttribute('style', 'flex:1;min-width:0')
    const h = document.createElement('b'); h.textContent = opts.card.title; h.setAttribute('style', 'font-size:16px;display:block;margin-bottom:4px')
    const p = document.createElement('div'); p.textContent = phone ? opts.card.short : opts.card.body; p.setAttribute('style', 'font-size:13.5px;color:var(--muted);line-height:1.35')
    const row = document.createElement('div'); row.setAttribute('style', 'display:flex;gap:8px;margin-top:8px;align-items:center')
    const mir = document.createElement('label'); mir.setAttribute('style', 'display:flex;gap:6px;align-items:center;font-size:14px;flex:1')
    const cb = document.createElement('input'); cb.type = 'checkbox'; cb.setAttribute('role', 'switch'); mir.appendChild(cb); mir.appendChild(document.createTextNode(opts.card.mirrored))
    const done = document.createElement('button'); done.className = 'primary'; done.textContent = opts.card.done; done.setAttribute('style', 'min-height:44px;padding:0 18px')
    row.appendChild(mir); row.appendChild(done)
    tx.appendChild(h); tx.appendChild(p); tx.appendChild(row); card.appendChild(tx)
    document.body.appendChild(card)
  }
}
