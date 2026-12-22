const L = (h) => { const c = [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)); return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]; };
const cr = (a, b) => { const [x, y] = [L(a), L(b)].sort((p, q) => q - p); return ((x + 0.05) / (y + 0.05)).toFixed(2); };
const themes = {
  'dark (home, how, install, hardware, 404)': { bg: '#0E0C0B', ink: '#F3EBE2', mu: '#B9ADA2', band: '#1A1614', fbg: '#161211', ac: '#F2652A', acink: '#0E0C0B', cl: '#8E8379', code: '#050404', codeink: '#EFE6DC' },
  'dark Moon': { bg: '#0E0C0B', ink: '#F3EBE2', mu: '#B9ADA2', band: '#1A1614', fbg: '#161211', ac: '#9DB7D5', acink: '#0E0C0B', cl: '#8E8379' },
  'dark Planetary': { bg: '#0E0C0B', ink: '#F3EBE2', mu: '#B9ADA2', band: '#1A1614', fbg: '#161211', ac: '#E0B558', acink: '#0E0C0B', cl: '#8E8379' },
  'dark Deep sky': { bg: '#0E0C0B', ink: '#F3EBE2', mu: '#B9ADA2', band: '#1A1614', fbg: '#161211', ac: '#B7A6F0', acink: '#0E0C0B', cl: '#8E8379' },
  'day (Solar)': { bg: '#F5EFE6', ink: '#1B1612', mu: '#574C44', band: '#EAE1D4', fbg: '#EAE1D4', ac: '#A93B0B', acink: '#FFFFFF', cl: '#7A6E64' },
};
for (const [n, t] of Object.entries(themes)) {
  console.log(n);
  for (const [lab, a, b, min] of [['ink on bg', t.ink, t.bg, 4.5], ['muted on bg', t.mu, t.bg, 4.5], ['muted on band', t.mu, t.band, 4.5], ['muted on footer', t.mu, t.fbg, 4.5], ['ink on footer', t.ink, t.fbg, 4.5], ['accent on bg', t.ac, t.bg, 4.5], ['accent on band', t.ac, t.band, 4.5], ['button text on accent', t.acink, t.ac, 4.5], ['border (cl) on bg, 3:1', t.cl, t.bg, 3]]) {
    const v = cr(a, b); console.log(`  ${lab.padEnd(26)} ${v}  ${v >= min ? 'pass' : 'FAIL'} (min ${min})`);
  }
}
console.log('code block: codeink on code', cr('#EFE6DC', '#050404'), '; day code', cr('#EFE6DC', '#14110F'));
console.log('hero caption #BDB2A8 on #0E0C0B', cr('#BDB2A8', '#0E0C0B'));
