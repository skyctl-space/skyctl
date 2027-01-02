// Static site generator: node src/build.mjs  (no dependencies; writes dist/*.html, sitemap.xml, robots.txt, site.css, site.js, favicon.svg)
// rustflare-legacy:file (the /404.html move page names the old product on purpose: for people still on 0.24 or older)
// The pages are meant to stay true for a year: no model lists, versions, dates or test states here. Those live in the manual.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { flowArt, storyArt, gearArt, modeArt, diffArt, archArt, eclipseArt, setupArt, tick, next } from './lib/art.mjs';
import { versioner } from './lib/version.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.join(here, '..');
const dist = path.resolve(root, process.env.SITE_OUT || 'dist'); // SITE_OUT=dist-026 builds a preview next to dist
// Switches for what is built but not yet released: site.config.json "live" (or SITE_LIVE=0.26,security). See features.json's note.

const cfg = JSON.parse(fs.readFileSync(path.join(root, 'site.config.json'), 'utf8'));
const img = JSON.parse(fs.readFileSync(path.join(here, 'img-manifest.json'), 'utf8'));
const LIVE = new Set((process.env.SITE_LIVE ?? (cfg.live || []).join(',')).split(',').map((x) => x.trim()).filter(Boolean));
const live = (k, yes, no = '') => (LIVE.has(k) ? yes : no);
const MANUAL = cfg.projectBase + '/manual/';
const APT = (cfg.aptBase || cfg.projectBase).replace(/^https?:\/\//, ''); // host (and path) of the apt repository, in the commands
const REPO = cfg.repo;
// The two beta apps' download addresses live in site.config.json "apps" and nowhere else. An empty testflightUrl shows "link coming soon".
const APPS = cfg.apps || {};
const TESTFLIGHT_URL = APPS.testflightUrl || '';
const ANDROID_URL = APPS.androidReleasesUrl || 'https://github.com/skyctl-space/skyctl-android/releases';
// SkyCtl Imager has its own page on skyctl.space, beside SunLapse (owner, 2026-12-29).
const IMAGER_PAGE = 'https://skyctl.space/imager/';
// The contact form: site.config.json "contact" (service, endpoint, accessKey). The key can also come from SITE_CONTACT_ACCESS_KEY at build time.
// Two field-name sets are known; a service that is not listed is added here, by name, and in the README.
const FORM_SETS = {
  web3forms: { endpoint: 'https://api.web3forms.com/submit', keyField: 'access_key', honeypot: 'botcheck', subject: 'subject', needsKey: true },
  formspree: { endpoint: '', keyField: '', honeypot: '_gotcha', subject: '_subject', needsKey: false },
};
const CT = cfg.contact || {};
const CTSET = FORM_SETS[CT.service || 'web3forms'];
if (!CTSET) throw new Error(`site.config.json contact.service "${CT.service}" is not one of ${Object.keys(FORM_SETS).join(', ')}`);
const CT_ENDPOINT = (CT.endpoint || CTSET.endpoint || '').trim();
const CT_KEY = (process.env.SITE_CONTACT_ACCESS_KEY ?? CT.accessKey ?? '').trim();
const CT_ON = !!CT_ENDPOINT && (!CTSET.needsKey || !!CT_KEY);
const CT_HOST = CT_ENDPOINT ? new URL(CT_ENDPOINT).origin : '';
const HW_DOC = MANUAL + 'reference/hardware/'; // the one place that lists models and what was tried on real equipment
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/* ---------- small pieces ---------- */
function pic(name, alt, sizes, { eager = false, cls = '' } = {}) {
  const m = img[name];
  const set = (ext) => m.widths.map((w) => `/img/${name}-${w.width}.${ext} ${w.width}w`).join(', ');
  const last = m.widths[m.widths.length - 1];
  const mid = m.widths[0];
  return `<picture><source type="image/avif" srcset="${set('avif')}" sizes="${sizes}"><source type="image/webp" srcset="${set('webp')}" sizes="${sizes}"><img${cls ? ` class="${cls}"` : ''} src="/img/${name}-${mid.width}.jpg" srcset="${set('jpg')}" sizes="${sizes}" width="${last.width}" height="${last.height}" alt="${esc(alt)}"${eager ? ' fetchpriority="high"' : ' loading="lazy" decoding="async"'}></picture>`;
}
const cmd = (text) => `<pre class="cmd"><code>${esc(text)}</code></pre>`;
const ic = (t) => `<code class="ic">${esc(t)}</code>`;
const PHOTO = 'Photo: Diego Dompe.';

/* ---------- shared sections ---------- */
const aptLines = (apt = APT) => `curl -fsSL https://${apt}/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://${apt} stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
sudo apt update && sudo apt install skyctl`;

const openPiLinux = (first) => `<li><div><h3>Open it</h3><p>${first} From a phone or computer on the same Wi-Fi, open ${live('0.26', ic('http://astropi.local/'), ic('http://astropi.local:8080/'))} (your own name in place of astropi${live('0.26', '; if that does not open, add :8080')}). ${live('0.26', 'The first time, a short setup sheet asks you to name the computer, check the time and say where you are. ')}No camera plugged in yet? Choose the simulated solar camera in the Camera tab and look around.</p><p>SkyCtl starts without a password. Set one in Settings before you use it on a network that is not yours.</p></div></li>`;
const aptStep = `<li><div><h3>Download and install SkyCtl</h3><p>These lines add SkyCtl’s signed apt repository and install the package. It starts by itself, now and at every boot.</p>${cmd(aptLines())}<p><a class="lk" href="${MANUAL}guide/updating/#with-a-downloaded-package">Install from downloaded packages instead</a></p></div></li>`;
const aptUpdate = `<li><div><h3>Update</h3><p>With nothing recording, run:</p>${cmd('sudo apt update && sudo apt install skyctl')}<p>Your settings and recordings are kept. A computer set up earlier with a ${ic('skyctl.space')} line keeps working; to use the new address, use the repository line above in its place.</p><p>Still using ${ic('https://skyctl-space.github.io/skyctl')}? ${ic('apt update')} fails on that address. Run this once (if your file is ${ic('skyctl.sources')}, put that name in the command):</p>${cmd("sudo sed -i 's#https://skyctl-space.github.io/skyctl#https://apt.skyctl.app#' /etc/apt/sources.list.d/skyctl.list && sudo apt update")}</div></li>`;
const appUpdate = (menu, without) => `<li><div><h3>Update</h3><p>SkyCtl looks once a day, and the ${menu} menu has <em>Check for updates</em>. It installs only when you say yes and nothing is running. If there is no such menu item, ${without}.</p></div></li>`;
const download = (href, label, note) => `<p class="actions dl"><a class="btn" href="${href}">${label}</a></p><p>${note}</p>`;
const needLine = (t) => `<p class="need"><strong>You need:</strong> ${t}</p>`;
const manualLine = (href, text) => `<p class="more"><a class="lk" href="${MANUAL}${href}">${text}</a></p>`;
// The makers' own download pages for their Windows camera drivers (checked 2026-12-26).
const WIN_DRIVERS = [
  ['ZWO', 'https://www.zwoastro.com/software/camera-driver/', 'the camera driver'],
  ['Player One', 'https://player-one-astronomy.com/service/software/', 'the camera native driver'],
  ['ToupTek', 'https://www.touptek-astro.com/downloads/', 'the Windows driver, which comes with ToupSky'],
  ['QHY', 'https://www.qhyccd.com/download/', 'the camera driver package, which also brings the camera firmware'],
  ['SVBONY', 'https://www.svbony.com/downloads/software-driver', 'the camera driver for your model'],
];
const CHOICES = [['pi', 'Raspberry Pi'], ['linux', 'Linux computer'], ['macos', 'macOS'], ['windows', 'Windows']];
// Four equal choices. Plain links to the four sections: without the script every section shows, one after the other.
const installSection = (hl = 'h3') => {
  const panel = (id, title, inner) => `
<div id="${id}" class="panel" data-panel="${id}">
<${hl} class="ph2">${title}</${hl}>
${inner}
</div>`;
  return `
<nav class="tabs choose" aria-label="Choose your computer">${CHOICES.map(([id, label]) => `<a class="chip" href="#${id}" data-tab="${id}">${label}</a>`).join('')}</nav>
${panel('pi', 'On a Raspberry Pi', `${needLine(`a Raspberry Pi 5 (a Pi 4 works) with its official power supply and cooling, a microSD card of 32 GB or more, a USB stick or SSD for the recordings, and another computer to prepare the card. About half an hour.`)}
<p class="need">Rather start from a ready card, with nothing to type? <a class="lk" href="#ready-image">SkyCtl OS</a> is a ready image with SkyCtl already installed. It is in development and not released yet.</p>
<ol class="steps">
<li><div><h3>Prepare the card</h3>${download('https://www.raspberrypi.com/software/', 'Get Raspberry Pi Imager', `In Imager choose your Pi and Raspberry Pi OS (64-bit). Under <em>Edit settings</em>, give it a name such as ${ic('astropi')}, a user and password, your Wi-Fi and Wi-Fi country, and turn SSH on.`)}</div></li>
<li><div><h3>Log in and update once</h3>${cmd('ssh <user>@astropi.local\nsudo apt update && sudo apt full-upgrade -y')}</div></li>
${aptStep}
${openPiLinux('The Pi needs no screen of its own.')}
${aptUpdate}
</ol>
${manualLine('guide/install/', 'The long version, with the drive, the field hotspot and troubleshooting')}`)}
${panel('linux', 'On a Linux computer', `${needLine(`an x86-64 mini PC, old laptop or virtual machine that stays at the telescope, with Debian 12 or newer or Ubuntu 22.04 or newer. The package is tested in clean containers with the simulators; no camera or mount has been tried on an x86 computer yet.`)}
<ol class="steps">
<li><div><h3>Prepare the computer</h3><p>Put it on your network, give it a name such as ${ic('astropi')}, and update it once.</p>${cmd('sudo apt update && sudo apt full-upgrade -y\nsudo apt install avahi-daemon bluez')}<p>${ic('avahi-daemon')} gives the ${ic('.local')} address, ${ic('bluez')} is for a Bluetooth mount.</p></div></li>
${aptStep}
${openPiLinux(`On the computer itself, open ${ic('http://localhost:8080/')}.`)}
${aptUpdate}
</ol>
${manualLine('guide/linux-computer/', 'What differs from a Raspberry Pi: firewall, laptop battery, virtual machines')}`)}
${panel('macos', 'On a Mac', `${needLine(`an Apple silicon Mac with macOS 15 or newer. Intel Macs are not supported. A ZWO EAF focuser needs macOS 27. The camera makers’ libraries are inside the app.`)}
<ol class="steps">
<li><div><h3>Download</h3>${download(`${REPO}/releases/latest`, 'Download for macOS', `Take ${ic('SkyCtl-macOS_<version>_arm64.dmg')}. The macOS files are added a little after a release is published.`)}</div></li>
<li><div><h3>Install</h3><p>Open the disk image and drag <em>SkyCtl</em> to <em>Applications</em>. With an account that is not an administrator, use the <em>Applications</em> folder in your home folder, so that updates can replace the app.</p></div></li>
<li><div><h3>Open it</h3><p>SkyCtl is signed and notarised by Apple, so it opens normally. macOS checks it with Apple the first time, so be online.</p><p class="mu">Downloaded a version before the first notarised release? Open <em>System Settings &gt; Privacy &amp; Security</em> and choose <em>Open Anyway</em> beside SkyCtl, once.</p><p>Allow what macOS asks for: removable volumes (to record to a USB drive), Bluetooth (a ZWO mount) and, with the firewall on, incoming connections for ${ic('skyctl-server')}.</p></div></li>
<li><div><h3>Use it here or from a phone</h3><p>On the Mac the screen is in SkyCtl’s own window. A phone or tablet on the same network opens ${ic('http://<the Mac’s name>.local:8080')} (the name is in <em>System Settings &gt; General &gt; Sharing</em>). Closing the window leaves SkyCtl running in the menu bar.</p></div></li>
${appUpdate('menu bar', 'download the new disk image, quit SkyCtl and replace the app')}
</ol>
<p class="mu">Not on a Mac: plate solving, Wi-Fi and hotspot setup, power off and remote access.</p>
${manualLine('guide/macos/', 'What is and is not supported on macOS')}`)}
${panel('windows', 'On Windows', `${needLine(`Windows 10 or 11, 64-bit. Only two cameras and one mount on one PC have been tried with it, and there is no promise that it does what the Linux version does. Do not rely on it for an event you cannot repeat.`)}
<div class="warn"><p><strong>First install your camera’s Windows driver</strong>, before you plug the camera in and before you install SkyCtl. SkyCtl does not include it.</p></div>
<ol class="steps">
<li><div><h3>Install the camera driver</h3><p>Get it from the maker’s own site:</p><ul class="drivers">${WIN_DRIVERS.map(([maker, url, what]) => `<li><a class="lk" href="${url}">${maker}</a>: ${what}</li>`).join('')}</ul><p>With SkyCtl, only the ZWO and Player One drivers have been used, with one camera each.</p></div></li>
<li><div><h3>Download SkyCtl</h3>${download(`${REPO}/releases/latest`, 'Download for Windows', `Take ${ic('SkyCtl-Windows_<version>_x64-setup.exe')}. The Windows files are added a little after a release is published.`)}</div></li>
<li><div><h3>Install it</h3><p>The installer is not code signed, so Windows warns you. The browser may ask you to <em>Keep</em> the file. On <em>Windows protected your PC</em>, choose <em>More info</em>, then <em>Run anyway</em>. If Smart App Control blocks it, there is no <em>Run anyway</em>: <a class="lk" href="${MANUAL}guide/windows/#install-it">read this first</a>. It installs for your user only, with no administrator password.</p><p>A ZWO filter wheel or rotator, or an SVBONY camera, also needs a Microsoft Visual C++ redistributable: <a class="lk" href="${MANUAL}guide/windows/#the-microsoft-runtimes">which one, and where to get it</a>. The installer offers the download when it is missing.</p></div></li>
<li><div><h3>Start it and let the phone in</h3><p>Start SkyCtl. When Windows Firewall asks about ${ic('skyctl-server')}, tick <em>Private networks</em> only and leave <em>Public networks</em> unticked.</p></div></li>
<li><div><h3>Use it here or from a phone</h3><p>On the computer the screen is in SkyCtl’s own window. A phone or tablet on the same network opens ${ic('http://<the computer’s address>:8080')}. If it cannot connect, set that network to <em>Private</em> in Windows’ network settings. Closing the window leaves SkyCtl running near the clock.</p></div></li>
${appUpdate('tray', 'quit SkyCtl, download the new installer and run it')}
</ol>
${manualLine('guide/windows/', 'What is and is not supported on Windows')}`)}`;
};

/* ---------- the feature list: ONE data file, src/data/features.json ---------- */
const FEATURES = JSON.parse(fs.readFileSync(path.join(here, 'data', 'features.json'), 'utf8'));
FEATURES.features = FEATURES.features.filter((f) => !f.needs || LIVE.has(f.needs)).map((f) => { for (const [k, v] of Object.entries(f.when || {})) if (LIVE.has(k)) Object.assign(f, v); delete f.when; return f; });
const featById = new Map(FEATURES.features.map((f) => [f.id, f]));
// A hand-written claim points at a row of the feature list. If the row is gone, the build stops.
const feat = (id) => { if (!featById.has(id)) throw new Error(`features.json has no row "${id}": a page still claims it`); return `/features/#${id}`; };
const DOC_LABEL = {
  'guide/install': 'Installation guide', 'guide/getting-started': 'Getting started', 'guide/linux-computer': 'A Linux computer', 'guide/screen': 'The screen', 'guide/walkthrough': 'Guided walkthrough',
  'guide/camera': 'Camera tab', 'guide/aim': 'Aim tab', 'guide/plate-solving': 'Plate solving', 'guide/track': 'Track tab', 'guide/record': 'Record tab', 'guide/more': 'More tab', 'guide/settings': 'Settings',
  'guide/phone-setup': 'Phone setup', 'guide/remote-access': 'Remote access', 'guide/first-run': 'First-run setup', 'guide/hotspot': 'Field networking', 'guide/pi-setup': 'Setting up the Pi', 'guide/stacking': 'Stacking', 'guide/profiles': 'Profiles', 'guide/recording-modes': 'After each burst',
  'guide/updating': 'Updating', 'guide/windows': 'Windows', 'guide/macos': 'macOS', 'guide/troubleshooting': 'Troubleshooting', 'guide/sending-diagnostics': 'Sending diagnostics', 'reference/agents': 'Agents', 'reference/hardware': 'Hardware', 'reference/capture-formats': 'Capture formats',
  'reference/file-formats': 'File formats', 'reference/device-images': 'Device images', 'reference/tracking-and-guiding': 'Tracking and guiding', 'reference/eclipse-accuracy': 'Eclipse accuracy', 'reference/api': 'HTTP API',
  'reference/debugging': 'Debugging and logs', 'project/architecture': 'Architecture', 'project/development': 'Development guide', 'project/zwo-ble-protocol': 'The Bluetooth protocol', 'project/translating': 'Translating',
  'project/ui-guidelines': 'Interface guidelines', 'project/apt-repository': 'The apt repository', 'project/roadmap': 'Roadmap',
};
// A path of the project repository becomes a link: docs/ pages are manual pages, anything else is the code on GitHub.
function docLink(d) {
  const [p, a] = d.split('#'); const hash = a ? '#' + a : '';
  if (p === 'docs/index.md') return [MANUAL, 'The manual'];
  if (p === 'docs/adr/README.md') return [MANUAL + 'adr/', 'The decisions'];
  if (p === 'docs/reference/openapi.json') return [MANUAL + 'reference/openapi.json', 'The OpenAPI file'];
  const m = p.match(/^docs\/(.+)\.md$/);
  if (m) {
    if (m[1].startsWith('adr/')) return [MANUAL + m[1] + '/', 'The decision'];
    if (!DOC_LABEL[m[1]]) throw new Error(`no label for the manual page ${m[1]} (DOC_LABEL in build.mjs)`);
    return [MANUAL + m[1] + '/' + hash, DOC_LABEL[m[1]]];
  }
  return [`${REPO}/${/\.[a-z]+$/.test(p) || p === 'LICENSE' ? 'blob' : 'tree'}/main/${p}`, p === 'LICENSE' ? 'The licence' : 'The code'];
}

/* ---------- page frame ---------- */
const NAV_MODES = [['solar', 'Sun', '/solar/'], ['moon', 'Moon', '/moon/'], ['planetary', 'Planets', '/planetary/'], ['deep', 'Deep sky', '/deep-sky/']];
const NAV_MAIN = [['features', 'Features', '/features/'], ['how', 'How it works', '/how-it-works/'], ['sky', 'Sky map', '/#sky'], ['tinkerers', 'For tinkerers', '/tinkerers/'], ['contact', 'Contact', '/contact/']];
const TAGLINE = 'Open-source software for imaging the Sun, the deep sky, the Moon and the planets.';
// The mark is one file, src/mark.svg, copied to /favicon.svg. Replace that file and every use follows.
const mark = (s) => `<img src="/favicon.svg" width="${s}" height="${s}" alt="">`;

function header(cur) {
  const chips = NAV_MODES.map(([k, l, h]) => `<a class="chip" href="${h}"${cur === k ? ' aria-current="page"' : ''}>${l}</a>`).join('');
  const links = NAV_MAIN.map(([k, l, h]) => `<a href="${h}"${cur === k ? ' aria-current="page"' : ''}>${l}</a>`).join('');
  return `<header class="hd"><div class="w"><a class="brand" href="/" aria-label="SkyCtl, home">${mark(28)}<span>SkyCtl</span></a><nav class="modes" aria-label="Modes">${chips}</nav><nav class="main-nav" aria-label="Main">${links}</nav><a class="btn inst" href="/install/"${cur === 'install' ? ' aria-current="page"' : ''}>Install</a></div></header>`;
}

function footer() {
  const li = (h, t) => `<li><a href="${h}">${t}</a></li>`;
  return `<footer class="ft"><div class="w"><div class="fgrid">
<div><a class="brand" href="/" aria-label="SkyCtl, home">${mark(26)}<span>SkyCtl</span></a><p class="mu" style="margin-top:10px;font-size:.95rem;max-width:22em">${TAGLINE}</p></div>
<nav aria-label="Modes (footer)"><h2>Modes</h2><ul>${li('/solar/', 'Sun')}${li('/moon/', 'Moon')}${li('/planetary/', 'Planets')}${li('/deep-sky/', 'Deep sky (preview)')}</ul></nav>
<nav aria-label="Learn"><h2>Learn</h2><ul>${li('/features/', 'Features')}${li('/how-it-works/', 'How it works')}${li('/#sky', 'Sky map')}${li('/hardware/', 'What you need')}${li('/install/', 'Install')}${li(MANUAL, 'The manual')}</ul></nav>
<nav aria-label="Project"><h2>Project</h2><ul>${li('/tinkerers/', 'For tinkerers')}${li(REPO, 'GitHub')}${li(REPO + '/releases', 'Release notes')}${li(REPO + '/issues/new/choose', 'Report a problem')}${li('/support/', 'Support')}${li('/contact/', 'Contact')}${li('/privacy/', 'Privacy')}${li('https://github.com/sponsors/skyctl-space', 'Sponsor on GitHub')}</ul></nav></div>
<div class="fine">
<p>SkyCtl is MIT licensed (<a class="lk" href="${REPO}/blob/main/docs/adr/0086-the-whole-project-is-mit.md">the decision</a>, <a class="lk" href="${REPO}/blob/main/LICENSE">the licence</a>). The camera libraries and the sky data that come with it keep their own licences: see the <a class="lk" href="${REPO}/blob/main/NOTICE.md">notices</a>.</p>
<p>Some features have so far run only on the simulators that come with SkyCtl; <a class="lk" href="${MANUAL}project/hardware-checklist/">the manual’s checklist</a> says what has been tried on real equipment.</p>
<p>It ships with camera libraries from ZWO, Player One, ToupTek (libtoupcam, © ToupTek), QHY (libqhyccd, © QHYCCD) and SVBONY, and builds on ideas and code from Vidoxide. The notices have the details. SkyCtl is an independent project, not affiliated with or endorsed by the makers of the products it works with. All product names and trademarks belong to their owners. The fonts on this site are used under the <a class="lk" href="/fonts/OFL.txt">SIL Open Font Licence</a>.</p>
<p>The app speaks English, Spanish and French. The Spanish and French are machine translations, and <a class="lk" href="${REPO}/issues">corrections are welcome</a>. This site and the manual are in English.</p></div>
</div></footer>`;
}

function page(p) {
  const url = cfg.siteOrigin + p.path;
  const day = p.mode === 'solar';
  const bodyCls = [day ? 't-day' : 't-dark', p.mode && p.mode !== 'solar' ? 'm-' + p.mode : ''].filter(Boolean).join(' ');
  const robots = p.noindex ? '<meta name="robots" content="noindex">' : '';
  const canon = p.noindex ? '' : `<link rel="canonical" href="${url}">`;
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(p.title)}</title>
<meta name="description" content="${esc(p.desc)}">
<meta name="color-scheme" content="${day ? 'light' : 'dark'}">
<meta name="theme-color" content="${day ? '#F5EFE6' : '#0E0C0B'}">
${robots}${canon}
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/apple-touch-icon.png">
<link rel="preload" href="/fonts/newsreader-latin-500-normal.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="/fonts/hanken-grotesk-latin-400-normal.woff2" as="font" type="font/woff2" crossorigin>
<meta property="og:type" content="website">
<meta property="og:site_name" content="SkyCtl">
<meta property="og:title" content="${esc(p.title)}">
<meta property="og:description" content="${esc(p.desc)}">
<meta property="og:url" content="${url}">
<meta property="og:image" content="${cfg.siteOrigin}/og-image.jpg">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="SkyCtl: open-source automation for astrophotography. Next to a screenshot of the app guiding on the Sun.">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="${esc(p.title)}">
<meta name="twitter:description" content="${esc(p.desc)}">
<meta name="twitter:image" content="${cfg.siteOrigin}/og-image.jpg">
<link rel="stylesheet" href="/site.css">
${p.head || ''}
${p.jsonld ? `<script type="application/ld+json">${JSON.stringify(p.jsonld)}</script>` : ''}
</head>
<body class="${bodyCls}">
<a class="skip" href="#main">Skip to the content</a>
${header(p.cur)}
<main id="main">
${p.body}
</main>
${footer()}
<script src="/site.js" defer></script>
</body>
</html>
`;
}

/* ---------- pages ---------- */
const sec = (id, title, inner, cls = '') => `<section class="sec ${cls}"${id ? ` id="${id}"` : ''}><div class="w"><h2>${title}</h2>${inner}</div></section>`;
const pages = [];
const heroAlt = 'The Sun in hydrogen-alpha: part of the orange disc, with prominences standing off its edge and dark filaments on the surface';
const heroCap = `The Sun in hydrogen-alpha, stacked from a SkyCtl recording. ${PHOTO}`;
const heroSets = (name) => { const m = img[name]; return { set: (ext) => m.widths.map((w) => `/img/${name}-${w.width}.${ext} ${w.width}w`).join(', '), last: m.widths[m.widths.length - 1], first: m.widths[0] }; };
const hv = heroSets('hero-view'), hf = heroSets('hero-full');
const heroAlt2 = 'A screenshot of SkyCtl running on an iPad during a live session. The camera view shows part of the Sun\'s grey disc, with its edge outlined by a dashed blue line, red target rings and cross-hairs, and an orange line to a green marker. A card reads Holding, 9.5 pixels error (averaged); the camera runs at 43.6 frames per second, and a banner says Recording 61 of 300 frames. On wide screens the whole screen is shown, with the Track panel and a Stop guiding button.';
const heroApp = `<picture><source media="(min-width:900px)" type="image/avif" srcset="${hf.set('avif')}" sizes="(min-width:1200px) 700px, 58vw"><source media="(min-width:900px)" type="image/webp" srcset="${hf.set('webp')}" sizes="(min-width:1200px) 700px, 58vw"><source media="(min-width:900px)" srcset="${hf.set('jpg')}" sizes="(min-width:1200px) 700px, 58vw"><source type="image/avif" srcset="${hv.set('avif')}" sizes="100vw"><source type="image/webp" srcset="${hv.set('webp')}" sizes="100vw"><img src="/img/hero-view-${hv.first.width}.jpg" srcset="${hv.set('jpg')}" sizes="100vw" width="${hv.last.width}" height="${hv.last.height}" alt="${esc(heroAlt2)}" fetchpriority="high" decoding="async"></picture>`;
const sunPhoto = (sizes, eager) => pic('hero', heroAlt, sizes, { eager });

// One closing call to action, used on every page but Install.
const cta = (title, text) => `<section class="sec cta"><div class="w"><h2>${title}</h2><p>${text}</p><div class="actions"><a class="btn" href="/install/">Install SkyCtl</a><a class="ghost" href="${MANUAL}">Read the manual</a></div></div></section>`;
const tryLine = 'No telescope set up today? SkyCtl comes with a practice Sun, so you can try every button indoors first.';
const PRACTICE = 'The practice Sun that comes with SkyCtl.';

// The real screen: in a drawn phone, or as a wide window.
const phoneShot = (name, alt, cap = '') => `<figure class="device"><div class="frame">${pic(name, alt, '(min-width:900px) 250px, 44vw')}</div>${cap ? `<figcaption class="cap">${cap}</figcaption>` : ''}</figure>`;
const trackAlt = 'The SkyCtl Track screen on a phone: the live picture with a dashed outline around the edge of a Sun that is larger than the frame, and under it three green ticks for Tracking, Calibrate and Hold position';
const recordAlt = 'The SkyCtl Record screen on a phone: the live picture, a Start button, and a plain summary of what Start will record';
const deskShot = (cap) => `<figure class="screen">${pic('app-desk', 'The SkyCtl screen on a wide display: most of the Sun is outside the frame, a dashed outline follows its edge, and the Track panel shows three green ticks and Holding, 3.1 pixels', '(min-width:1160px) 620px, (min-width:900px) 54vw, 100vw')}<figcaption class="cap">${cap}</figcaption></figure>`;
const more = (href, text) => `<p class="more"><a class="lk" href="${href}">${text}</a></p>`;

/* HOME */
const modeCard = (href, art, name, why, soon) => `<li><a class="mcard${soon ? ' soon' : ''}" href="${href}"><span class="ph">${art}</span><span class="tx"><strong>${name}${soon ? ' <small>preview</small>' : ''}</strong><span>${why}</span></span></a></li>`;
const cardSizes = '(min-width:1000px) 200px, (min-width:640px) 30vw, 112px';
const modes = `<ul class="mcards">
${modeCard('/solar/#white-light', modeArt.white, 'Sun, white light', 'Sunspots and eclipses, through a safe solar filter.')}
${modeCard('/solar/#hydrogen-alpha', pic('hero', 'The edge of the Sun in hydrogen-alpha, with prominences', cardSizes, { cls: 'crop-ha' }), 'Sun, hydrogen-alpha', 'Prominences on the edge, filaments on the surface.')}
${modeCard('/moon/', modeArt.moon, 'Moon', 'Craters and seas, followed at the Moon’s own speed.')}
${modeCard('/planetary/', pic('saturn', 'Saturn and its rings, a single frame', '360px', { cls: 'zoom' }), 'Planets', 'Jupiter, Saturn and Mars, sharp from thousands of short frames.')}
${modeCard('/deep-sky/', modeArt.deep, 'Deep sky', 'Galaxies and nebulae. A preview, still being built.', true)}
</ul>`;

// The six reasons. Each points at a row of the feature list (feat() stops the build when the row is gone).
const diff = (art, title, text, hook, href, link) => `<li><span class="art">${art}</span><div><h3>${title}</h3><p>${text}</p></div><p class="hook">${hook} <a class="lk" href="${href}">${link}</a></p></li>`;
const diffs = `<ol class="diffs">
${diff(diffArt.unattended, 'A day of bursts, without you.', 'Ask for a burst every few minutes and walk away. The plan lives on the computer, so it carries on after a camera drop or a restart, and the mount goes home at the end.', 'A plan kept on disk. The automatic meridian flip is built and is being proven on real mounts.', feat('a-sequence-that-carries-on-by-itself'), 'Sequences')}
${diff(diffArt.open, 'Open, and built to be scripted.', 'MIT licensed, in one repository (the camera libraries and sky data that come with it keep their own licences). Everything the screen does is an HTTP call you can make yourself, described in a standard file that the computer serves.', 'An OpenAPI description of every operation.', feat('an-http-api-for-everything'), 'The API')}
${diff(diffArt.ai, 'AI-friendly, with the brakes on.', 'Every operation says whether it only reads, changes a setting, moves the mount or deletes. An assistant knows what it may call freely and what it must ask you first, and it can only look until you allow more.', 'An MCP server that is read-only by default.', feat('an-mcp-server-for-assistants'), 'Assistants')}
${diff(diffArt.raw, 'Raw data that stays yours.', 'Every frame is saved as the camera delivered it, with the story of the session written beside it. Take the files to AutoStakkert, Siril or PIPP. No account, no cloud, no internet at the telescope.', 'SER or FITS; processing is for the display only.', feat('raw-recordings'), 'Recordings')}
${diff(diffArt.stack, 'It stacks while you record, and says which are good.', 'A stacker runs beside the recorder on the same small computer. Sharp stills appear during the session, every burst gets a seeing score, and the best bursts can be stacked together.', 'A separate process that reads the frames in memory.', feat('a-stacker-beside-the-recorder'), 'The stacker')}
${diff(diffArt.cloud, 'It guides on the target itself.', 'No guide scope and no guide star. SkyCtl holds the target by what the main camera sees, and a passing cloud or a shadow across the lens does not move the mount.', 'One gated model, then the drift it has learned.', feat('the-disc-is-the-guide-star'), 'Tracking')}
</ol>`;

const points = (rows) => `<ul class="points">${rows.map(([t, d]) => `<li><strong>${t}</strong> ${d}</li>`).join('')}</ul>`;
// The first two minutes (0.26): what a person does the first time. Built only when the 0.26 switch is on.
const firstRun = () => `<div class="split"><div><p class="body">You do not edit a file or learn a port number. Open the computer on your phone and a short sheet asks what it needs. Every step can wait, and the computer remembers where you stopped, even on another phone.</p>${points([
    ['Open it by name.', 'Type the name you gave it, such as <code class="ic" style="white-space:nowrap">garden-scope.local</code>. No port number, and two computers on one network cannot be mixed up.'],
    ['Name it, and set the clock.', 'The phone tells the computer its time zone, and the time if the computer’s clock is wrong, so your files carry the right times.'],
    ['Say where you are.', 'Share your phone’s location or type it. Go to and the eclipse times need it, and it goes from your phone to the computer only.'],
    ['Then take the tour.', 'It lights up the controls in the order you need them.'],
  ])}${more(MANUAL + 'guide/first-run/', 'The first-run guide, step by step')}</div>
<div class="art pad">${setupArt}</div></div>`;

const forYou = `<ul class="ifs">
<li>${tick}<span><strong>If you want sessions that run themselves.</strong> Set the plan, start it, and come back to recordings and stacks.</span></li>
<li>${tick}<span><strong>If you like open tools and scripting.</strong> Open source (MIT), a documented API, and files in formats every stacker reads.</span></li>
<li>${tick}<span><strong>If you would rather stand at the telescope</strong> with a phone in your hand than sit behind a laptop.</span></li>
<li>${tick}<span><strong>If the telescope’s technical side puts you off.</strong> ${live('0.26', 'A setup sheet on your phone asks the few things the computer needs, and a guided tour and a glossary explain the words.', 'A guided tour and a glossary explain the words as you meet them.')}</span></li>
<li>${tick}<span><strong>If you would like to try before you buy anything.</strong> A practice Sun comes with SkyCtl, so you can press every button indoors first.</span></li>
<li>${tick}<span><strong>If you image the Sun, the Moon or the planets.</strong> That is what SkyCtl does best today. Deep sky is a preview.</span></li>
</ul>
<p class="aside">You never have to program. You do follow an install guide once, for a Raspberry Pi, a Linux computer, a Mac or a Windows PC.</p>`;

const promAlt = 'A screenshot of SkyCtl in the Prominence view. The Sun\'s disc is blacked out and only a thin bright arc of its edge shows, with a small bright prominence on it. A dashed blue line follows the edge, red target rings are centred on the view, and a card reads Guiding, 14.9 pixels error (averaged). A strip under the picture shows the recording\'s buffer at 0 % and no dropped frames.';
const promShot = `<figure class="prom"><picture><source type="image/avif" srcset="${heroSets('section-prominence').set('avif')}" sizes="(min-width:900px) 680px, 100vw"><source type="image/webp" srcset="${heroSets('section-prominence').set('webp')}" sizes="(min-width:900px) 680px, 100vw"><img src="/img/section-prominence-640.jpg" srcset="${heroSets('section-prominence').set('jpg')}" sizes="(min-width:900px) 680px, 100vw" width="${heroSets('section-prominence').last.width}" height="${heroSets('section-prominence').last.height}" alt="${esc(promAlt)}" loading="lazy" decoding="async"></picture><figcaption class="cap"><strong>The Prominence view.</strong> The Prominence button blacks out the Sun\'s disc on the screen so you can set the exposure for the edge, where the prominences are. It changes only what you see. Here the guider is still holding the Sun while a recording runs. ${PRACTICE}</figcaption></figure>`;
const oneScreen = `<div class="why wide"><ol class="reasons">
<li><h3>A screen that does not move.</h3><p>The page never scrolls and the picture keeps its size, so your thumb lands on the button it aimed at. Warnings appear in one bar and never push the controls around.</p></li>
<li><h3>A guided first session.</h3><p>Tours light up the controls in the order you need them, and a glossary explains the words. The screen speaks English, Spanish and French.</p></li>
<li><h3>It works in the field.</h3><p>Nothing to install on the phone and nothing that needs the internet. No Wi-Fi where you observe? The computer makes its own.</p></li>
${live('0.26', '<li><h3>Easy on your night eyes.</h3><p>A day theme for bright sun, a dark one for the evening, and a red one that keeps your eyes dark-adapted at the eyepiece.</p></li>')}</ol><div class="duo">${phoneShot('app-track', trackAlt)}${phoneShot('app-record', recordAlt)}<p class="cap">Holding a target, and the plan for a recording. ${PRACTICE}</p></div></div>${promShot}`;

// Six facts for the technical reader. Each one is a row of the feature list.
const FACTS = [
  ['one-engine-owns-the-hardware', 'One engine thread owns the camera and the mount. Everything else sends it commands.'],
  ['one-model-of-where-the-sun-is', 'One model of where the target is. The outline, the prominence mask and the guider all read it.'],
  ['detection-that-ignores-shadows', 'Nothing moves the mount on a single measurement. Edge points pass RANSAC and the model’s gate first.'],
  ['a-ram-buffer-in-front-of-the-drive', 'Recordings are raw SER or FITS, through a ring in shared memory that the stacker reads without a copy.'],
  ['a-sequence-that-carries-on-by-itself', 'A sequence is a plan kept on disk. It resumes after a camera drop, a crash or an update.'],
  ['an-http-api-for-everything', 'Every HTTP operation is in an OpenAPI description, tagged read, debug, settings, session, moves or destructive.'],
];
const facts = `<ul class="facts">${FACTS.map(([id, t]) => `<li><a href="${feat(id)}">${t}</a></li>`).join('')}</ul>`;

const flowItem = (art, t, d, first) => `<li>${first ? '' : next}<span class="art">${art}</span><strong>${t}</strong><span>${d}</span></li>`;
const flow = `<ol class="flow">
${flowItem(flowArt.scope, 'Your telescope', 'with a camera and a motorised mount.', true)}
${flowItem(flowArt.box, 'A small computer', 'runs SkyCtl and talks to both.')}
${flowItem(flowArt.phone, 'Your phone', 'shows the live picture and every control.')}
${flowItem(pic('hero', 'A finished picture of the Sun', '(min-width:900px) 240px, 80vw', { cls: 'crop-ha' }), 'Your picture', 'recorded, stacked and ready to download.')}
</ol>`;

const HOME_DESC = 'Open-source software for the computer at your telescope: a Raspberry Pi, Linux, macOS or Windows. It aims the mount, guides on the Sun or the target itself, records raw frames and stacks them. You drive it from a phone.';
pages.push({ path: '/', file: 'index.html', cur: '', title: 'SkyCtl: the Sun and the deep sky from a Raspberry Pi',
  desc: HOME_DESC,
  jsonld: { '@context': 'https://schema.org', '@type': 'SoftwareApplication', name: 'SkyCtl', applicationCategory: 'MultimediaApplication', operatingSystem: 'Linux, macOS, Windows', license: 'https://opensource.org/licenses/MIT', url: cfg.siteOrigin + '/', codeRepository: REPO, description: 'Open-source software that automates an astrophotography session: it runs the camera and the mount from a phone, has a documented HTTP API, and records raw data.' },
  body: `<section class="hero2"><div class="w"><h1>The Sun and the deep sky, from a Raspberry Pi and your phone.</h1>
<p class="lead">SkyCtl is open-source software for the computer at your telescope: a Raspberry Pi or another Linux computer, with apps for Apple silicon Macs and Windows too. It aims the mount, holds the target by what the camera sees, records raw frames and stacks them, while you watch from any phone. It is open source (MIT), native on Linux, and tested on simulators before it meets your telescope.</p>
<div class="halves"><div class="half"><a class="hpic" href="/solar/" tabindex="-1" aria-hidden="true">${pic('hero', heroAlt, '(min-width:900px) 40vw, 100vw', { cls: 'crop-ha', eager: true })}</a><h2>The Sun</h2><p>White light and hydrogen-alpha. At noon there are no stars, so SkyCtl guides on the disc itself, through passing cloud. The best-proven mode.</p><div class="actions"><a class="btn" href="/solar/">The Sun with SkyCtl</a></div></div>
<div class="half"><a class="hpic" href="/deep-sky/" tabindex="-1" aria-hidden="true">${pic('skymap-demo', 'The sky map: a dark map of the stars around Orion, with constellation lines and a small rectangle showing where a telescope points', '(min-width:900px) 40vw, 100vw', { eager: true })}</a><h2>The deep sky</h2><p>A sky map, search and Go to, long exposures and plate solving, as a preview. Guiding on stars and a plan for the whole night are being built and have not yet had a real night.</p><div class="actions"><a class="btn" href="/deep-sky/">The deep sky with SkyCtl</a></div></div></div>
<p class="mu halves-more">The Moon and the planets are in too: <a class="lk" href="/moon/">the Moon</a>, <a class="lk" href="/planetary/">Jupiter, Saturn and Mars</a>. A young project: <a class="lk" href="${MANUAL}project/hardware-checklist/">what has run on real equipment</a>. A ready system for a Raspberry Pi, with nothing to type: <a class="lk" href="${IMAGER_PAGE}">SkyCtl Imager</a> (beta 4 is out, with the window app and the command-line tool; only part of it has run on real equipment). Beta apps for iPhone and iPad (TestFlight link coming) and for Android (a file from GitHub), free: they find the SkyCtl boxes on your network, remember them and open them. <a class="lk" href="/install/#apps">Get them</a>.</p>
<div class="actions"><a class="btn" href="/install/">Install SkyCtl</a><a class="ghost" href="#why">See why it is different</a></div></div></section>
${sec('why', 'Why it is different', `<p>Deep-sky suites guide on stars, and at noon there are none. Planetary capture programs want a laptop at the telescope. Phone-controlled boxes are closed and tied to one maker’s cameras. SkyCtl guides on the Sun, the Moon or the planet itself, runs on a computer you already own with cameras from four makers, and every part of it can be read and scripted.</p>${diffs}<div class="actions" style="margin-top:36px"><a class="btn" href="/features/#apart">All the features</a><a class="ghost" href="/tinkerers/">For tinkerers</a></div>`)}
${sec('made', 'How it is made', `<p>SkyCtl is inspired by the tools that came before it, and aims at one thing: software that just works.</p>${points([
    ['Open source, with a permissive licence.', 'MIT: read it, change it, share it. The camera libraries and the sky data that come with it keep their own licences.'],
    ['Linux native.', 'It runs on a Raspberry Pi or an x86-64 Linux computer. The screen is a web page, so a phone needs no app. There is also a macOS app for Apple silicon Macs, and a Windows app, tried with only two cameras and one mount on one PC.'],
    ['Written with agentic AI, supervised by people.', 'Expert software engineers and amateur astrophotographers direct the work, review it and test it under the sky. We say so openly.'],
    ['An architecture built for change.', 'One engine owns the hardware and every part talks to it the same way, so a new feature is a matter of months, where such software used to take years.'],
    ['Collaborative, and not for profit.', 'It is a shared project that does not aim at profit. Reports from your own equipment are the most useful thing you can give it.'],
    ['Tested before it meets the sky.', 'Over 2,000 Rust tests, including mock-device protocol tests and closed-loop guiding tests; real-time eclipse simulations; simulators for the camera, mount, focuser, filter wheel, rotator and flat cover; over 1,000 browser tests, each run on a phone and a desktop screen; and install tests in clean Debian and Ubuntu containers.'],
    ['What simulators cannot prove.', 'A simulator cannot tell us how a real mount behaves. Hardware is checked step by step, with the community: <a class="lk" href="${MANUAL}project/hardware-checklist/">the hardware checklist</a> says what has run on real equipment, and <a class="lk" href="${REPO}/issues/new/choose">GitHub issues</a> is where your report goes.'],
  ])}`)}
${sec('modes', 'What it does today, and where it is going', `<p>SkyCtl started with the Sun, the Moon and the planets. Deep sky is a preview.</p>${modes}`, 'band')}
${sec('one-screen', 'The whole observatory on one screen', `${oneScreen}${more('/how-it-works/', 'See a session, step by step')}`)}
${live('0.26', sec('first-run', 'Set up from your phone, in two minutes', firstRun(), 'band'))}
${live('0.26', sec('remote', 'Away from home? Reach it from anywhere', `<p>SkyCtl can reach your telescope from a hotel, a dark-sky site or the other side of the country, with no port opened on your router. It does it through Tailscale, a service that links your own devices into one private network. Install Tailscale on the computer and on your phone, sign in to the same account, and SkyCtl’s Settings page does the rest: one switch gives the computer a private https address that only your devices can open. Tailscale has a free plan for personal use; its <a class="lk" href="https://tailscale.com/pricing" rel="noopener">pricing page</a> says what it includes today.</p><p style="max-width:42em;color:var(--mu);margin-top:14px">You choose who comes in. A person you list by their Tailscale login gets in without a password; anyone else needs the password or a code shown on the computer. Nothing is open to the public internet.</p>${more(MANUAL + 'guide/remote-access/', 'Remote access, in the manual')}`))}
${sec('updates', 'Updates you can undo', `<p class="body">A new version should never cost you a night. SkyCtl looks for updates and installs one when you press the button, never on its own and never during a recording. If you do not like the new version, you go back to the one you had, with your settings as they were.</p>${points([
['Go back to an earlier version.', 'Pick any version you have run from the list. The ones you marked good come first, and you can keep a note on each: “great on the Sun session”, “the flip went wrong”.'],
['Your settings come back with it.', 'Before every update SkyCtl copies your settings, so going back does not leave an older version trying to read settings it does not know. Recordings, calibration frames and logs are never touched.'],
['If a new version does not start, the computer goes back by itself.', 'On a Raspberry Pi, a SkyCtl OS box or a Linux computer, a version that does not answer within four minutes is replaced by the one you had, with its settings. The Windows and macOS apps ask you first.'],
['Pin a version for an important weekend.', 'Nothing, not even <code>apt upgrade</code>, changes a pinned version until you unpin it.'],
['Works in a field with no internet.', 'On Linux the last versions you used stay on the computer, so going back needs no network.']
])}<div class="depths"><p class="depth"><strong>In the beta today.</strong> This arrives with 1.0.0-beta6. It has been tested on simulators and in containers only: it has not yet run on a real Raspberry Pi, or on a real Windows or macOS install. Until it has, update in daylight, with nothing recording, and do not count on it the night before an event you cannot repeat.</p></div>${more(MANUAL + 'guide/updating/', 'Updating and going back, in the manual')}`)}
${sec('for-you', 'Is SkyCtl for you?', `${forYou}${more('/hardware/', 'What you need')}`, 'band')}
${sec('sky', 'The sky map', `<p class="body">A map of the night sky that comes with SkyCtl. It is the first piece of the deep-sky mode to be built, and it also works when you image the Sun, the Moon or the planets. You can try it in your browser now, with no telescope and nothing to install.</p><div class="actions" style="margin-top:22px"><a class="btn" href="${cfg.siteOrigin}/skyview/">Open the live demo</a><a class="ghost" href="${MANUAL}guide/sky/">The sky guide, in the manual</a></div><ul class="points"><li><strong>Search any object.</strong> By number or by name: Messier, NGC and IC objects, named stars, and the Sun, the Moon and the planets. </li><li><strong>What is up tonight, and when.</strong> Each object says whether it is above the horizon now, when it is highest and when it sets. On the deep-sky profile a Tonight list shows what stays high enough, for long enough, in the dark.</li><li><strong>A Sun guard before every Go to.</strong> Go to an object asks the computer what it would do, shows you, and only then moves the mount. A target within 15 degrees of the Sun needs you to confirm that a solar filter covers the telescope.</li><li><strong>Go to a catalogue object</strong> from its card on the map or from the search. Tapping the map only selects; the card’s Go to is the only thing that moves the mount.</li><li><strong>Observation lists.</strong> Keep ordered lists with notes and your own objects by coordinates, on the computer, and import or export them as CSV or JSON.</li><li><strong>Your sensor’s field on the map.</strong> The card works out the frame your optics give and whether the object fits it. The map can draw the camera’s field and where the mount points.</li><li><strong>The Moon and the planets, as pictures, with their phase.</strong> Saturn’s rings open as much as they really are.</li><li><strong>Colour sky imagery</strong> behind the stars, from the Digitized Sky Survey.</li></ul><figure class="prom"><picture><source type="image/avif" srcset="/img/skymap-demo-640.avif 640w, /img/skymap-demo-960.avif 960w, /img/skymap-demo-1430.avif 1430w" sizes="(min-width:900px) 680px, 100vw"><source type="image/webp" srcset="/img/skymap-demo-640.webp 640w, /img/skymap-demo-960.webp 960w, /img/skymap-demo-1430.webp 1430w" sizes="(min-width:900px) 680px, 100vw"><img src="/img/skymap-demo-640.jpg" srcset="/img/skymap-demo-640.jpg 640w, /img/skymap-demo-960.jpg 960w, /img/skymap-demo-1430.jpg 1430w" sizes="(min-width:900px) 680px, 100vw" width="1430" height="894" alt="The sky map demo in a browser: a dark map of the stars around Orion, with constellation lines, star names, purple ellipses for galaxies and nebulae, a faint colour photograph of the sky behind them, and a small yellow rectangle with a green cross marking where a telescope points, on the Orion Nebula. A search box and a Layers button are at the top, and a bar of tabs at the bottom." loading="lazy" decoding="async"></picture><figcaption class="cap"><strong>The sky map, in the live demo.</strong> Orion at an example site, with the sensor’s field drawn on the Orion Nebula. Search, Layers and the lists are on the screen; the demo never touches a telescope.</figcaption></figure><div class="depths"><p class="depth"><strong>In the box today.</strong> The Sky sheet has the map, search, Tonight, Go to with the Sun guard, lists and framing, on every profile. It is new: most of it has run on the simulators only. The deep-sky mode is a preview that whoever runs the computer switches on; it is not finished.</p><p class="depth"><strong>Coming.</strong> The map inside the deep-sky Frame screen, with the field following your telescope while you frame a target.</p><p class="depth" id="sky-credits"><strong>Credits.</strong> The code is MIT. The sky data keeps its own licences. Stars: ESA, the Hipparcos and Tycho-2 catalogues (CC BY-NC 3.0 IGO). Deep-sky objects: OpenNGC (CC BY-SA 4.0). Star names: IAU Working Group on Star Names. Constellation figures: d3-celestial (BSD-3-Clause). Sky pictures: the Digitized Sky Survey, STScI/NASA, colour version by CDS, Strasbourg. <strong>The star data and the sky pictures are for non-commercial use.</strong> <a class="lk" href="${REPO}/blob/main/NOTICE.md">Full credits and licences</a></p></div>`)}
<section class="sec tech" id="inside"><div class="w"><h2>Built for people who care how it works</h2><p>The design is simple to state, and all of it is open.</p>${facts}<div class="actions" style="margin-top:32px"><a class="btn" href="/tinkerers/">For tinkerers</a><a class="ghost" href="${REPO}">The code on GitHub</a></div></div></section>
${sec('how', 'Three things and a cable', `${flow}${more('/hardware/', 'What you need')}`, 'band')}
${cta('Install it this evening.', `Choose a Raspberry Pi, a Linux computer, a Mac or a Windows PC. ${tryLine}`)}`,
});

/* HOW IT WORKS */
const step = (art, t, d, easy) => `<li><span class="art">${art}</span><div><h2>${t}</h2><p>${d}</p><p class="easy">${easy}</p></div></li>`;
pages.push({ path: '/how-it-works/', file: 'how-it-works/index.html', cur: 'how', title: 'How SkyCtl works: a session in five steps',
  desc: 'Set up, point, let SkyCtl hold the target, record, then stack and share. A session with SkyCtl in five pictures, and what runs on the computer.',
  body: `<section class="sec"><div class="w"><h1>A session in five steps</h1><p class="lead" style="margin-top:20px">From a telescope on the lawn to a picture on your phone. This one is the Sun. The Moon and the planets go the same way.</p>
<ol class="story">
${step(storyArt.setup, 'Set up', `Strap the small computer to the tripod and plug in the camera and the mount. Then open SkyCtl on your phone.${live('0.26', ' The first time, a short sheet names the computer and sets the time and your place.')}`, `Press <a class="lk" href="${feat('find-my-mount')}">Find my mount</a> and SkyCtl names the mount that answered.`)}
${step(storyArt.point, 'Point at the Sun', 'Tap Go to Sun. The mount turns to it and the live picture appears on your phone.', `SkyCtl <a class="lk" href="${feat('a-pointing-offset-learned-by-daylight')}">learns where your mount really points</a>, so the next Go to lands closer.`)}
${step(storyArt.track, 'It keeps tracking', 'SkyCtl holds the Sun where you framed it. If a cloud drifts past, it waits and picks up again.', `<a class="lk" href="${feat('the-disc-is-the-guide-star')}">The Sun itself is the guide star</a>: no guide scope, no second camera.`)}
${step(storyArt.record, 'Record', 'Press Start. Take one video, or a short burst every few minutes for a whole afternoon.', `A day of bursts <a class="lk" href="${feat('a-sequence-that-carries-on-by-itself')}">carries on by itself</a> after a camera drop or a restart.`)}
${step(storyArt.stack, 'Stack and share', 'SkyCtl stacks the sharpest frames into one picture. Download it to your phone, or take the raw video home.', `Every stack is <a class="lk" href="${feat('stacks-graded-against-their-folder')}">graded against the others of the day</a>, so the soft ones are found for you.`)}
</ol>
<p class="more">Want every screen and setting? <a class="lk" href="${MANUAL}guide/walkthrough/">The manual’s walkthrough</a> has them.</p></div></section>
<section class="sec band" id="inside"><div class="w"><div class="split"><div><h2>What runs on the computer</h2>
<p class="body">Two programs run on the small computer. The recorder has one engine that owns the camera and the mount, and it puts every frame into a ring in memory. The stacker is a separate, low-priority program that reads the same ring.</p>
<p class="body">Your phone only shows and asks. The computer never depends on it: lose the Wi-Fi and the recording goes on.</p>
<div class="actions" style="margin-top:24px"><a class="btn" href="/tinkerers/">For tinkerers</a></div></div>
<div class="art pad">${archArt}</div></div></div></section>
${cta('Your turn.', `Check <a class="lk" href="/hardware/">what you need</a>, then install. ${tryLine}`)}` });

/* MODE PAGES */
const benefits = (rows) => `<ol class="reasons three">${rows.map(([t, d]) => `<li><h3>${t}</h3><p>${d}</p></li>`).join('')}</ol>`;
const needs = (rows, note = '') => `<ul class="needs">${rows.map((r) => `<li>${tick}<span>${r}</span></li>`).join('')}</ul><p class="aside">${note}The makes SkyCtl works with are on the <a class="lk" href="/hardware/">what you need</a> page.</p>`;
const BOX = 'A Raspberry Pi, a Linux computer, an Apple silicon Mac or a Windows PC for SkyCtl, and your phone.';

pages.push({ path: '/solar/', file: 'solar/index.html', cur: 'solar', mode: 'solar', title: 'The Sun with SkyCtl: white light, hydrogen-alpha and eclipses',
  desc: 'SkyCtl follows the Sun itself, through passing cloud, so you can record for hours from your phone. White light, hydrogen-alpha and eclipses.',
  body: `<section class="hero"><div class="tx"><h1>The Sun, held for hours.</h1>
<p class="lead">White light or hydrogen-alpha. SkyCtl follows the Sun itself, so you can record all afternoon and watch from your phone in the shade.</p>
<p class="mu">Always through a solar filter made for your telescope.</p>
<div class="actions"><a class="btn" href="/install/">Install SkyCtl</a><a class="ghost" href="/how-it-works/">See how it works</a></div></div>
<figure>${sunPhoto('(min-width:900px) 46vw, 100vw', true)}<figcaption class="cap">${heroCap}</figcaption></figure></section>
<section class="sec" id="holds"><div class="w"><h2>It holds the Sun, not a star</h2><p>At noon there are no stars to guide on. SkyCtl uses the Sun.</p>
<div class="split wide"><div>${points([
    ['The whole disc, a part of it, or a sunspot.', 'Zoomed in until the Sun is larger than the picture, SkyCtl follows the edge it can see. With no edge in view it follows a feature on the surface.'],
    ['Cloud and shadows move nothing.', 'A branch or a thin cloud across the lens is ignored. If the Sun is hidden, the mount keeps going for minutes on the drift SkyCtl has learned, and the framing is there when the light comes back.'],
    ['Across the meridian: built, still being proven.', 'SkyCtl pauses the recording, flips the mount and searches for the Sun. On our own mount the flip works and the search has not yet found the Sun by itself; until it does, plan to re-frame by hand after a flip.'],
  ])}
<p class="depth">Underneath is one model of where the Sun is: a centre, a radius and a drift, fed by a circle fitted to the visible edge. Measurements that jump are set aside until they agree with each other, and nothing moves the mount on a single one. The outline on the screen, the prominence mask and the guider all read that one model.</p>
<div class="actions" style="margin-top:22px"><a class="ghost" href="${MANUAL}guide/track/">Track, in the manual</a><a class="ghost" href="${MANUAL}reference/tracking-and-guiding/">How tracking works</a></div></div>
${deskShot(`The dashed outline is where SkyCtl knows the Sun to be, with most of the disc outside the frame. ${PRACTICE}`)}</div></div></section>
<section class="sec band" id="white-light"><div class="w"><div class="split"><div><h2>White light</h2><p class="body">Sunspots and granulation from short bursts, with any telescope and a solar filter over the front.</p>
${points([
    ['Bursts on a schedule.', 'Say 100 frames every 30 seconds and leave it. Each burst is stacked on the computer while the next one records.'],
    ['The sharp minutes, found for you.', 'Every burst gets a seeing score, and the best bursts of the day can be stacked together.'],
    ['Flats in three steps.', 'SkyCtl guides you through the flat, then applies the right flat and dark by itself.'],
  ])}
<div class="actions" style="margin-top:22px"><a class="ghost" href="/features/#g-capture">Features: capture</a></div></div>
<figure class="round small">${modeArt.white}</figure></div></div></section>
<section class="sec" id="hydrogen-alpha"><div class="w"><h2>Hydrogen-alpha</h2><p>The surface and the prominences from one session, through a hydrogen-alpha telescope.</p>
${benefits([
    ['Prominence view.', 'Hide the bright disc on the live picture and set the exposure for the faint prominences. The mask stays on the Sun through passing cloud.'],
    ['Two exposures, one recording.', 'A short exposure for the surface and a long one for the edge alternate, and both are kept raw.'],
    ['A black disc, drawn once.', 'The Sun’s position is saved with every prominence frame, so the disc is masked a single time, on the finished stack.'],
  ])}
<figure class="wide">${pic('lanes', 'Two views from one recording: the Sun’s surface in hydrogen-alpha on the left, and on the right the same Sun with the disc hidden so the prominences around the edge show', '(min-width:1160px) 1040px, 100vw')}<figcaption class="cap">One recording, two exposures: the surface, and the prominences with the disc hidden. ${PHOTO}</figcaption></figure>
<div class="actions" style="margin-top:22px"><a class="ghost" href="${feat('disc-and-prominences-in-one-recording')}">Features: prominences</a></div></div></section>
<section class="sec band" id="eclipse"><div class="w"><div class="split"><div><h2>Ready for an eclipse</h2><p class="body">Know the times, rehearse the day, and keep the Sun framed through totality.</p>
${points([
    ['The next eclipse at your site.', 'Contact times for where you stand, good to about 3 seconds.'],
    ['A rehearsal on the kitchen table.', 'Play the whole eclipse at up to 60 times the speed through the real tracker, with Baily’s beads and the diamond ring.'],
    ['Exposures for each phase.', 'Up to six exposures cycle in one recording, with presets for the phases of an eclipse.'],
  ])}
<p class="depth">The eclipse support has been built and rehearsed on the simulators. Its contact times were checked against NASA’s published figures: the contact times at Dallas on 2024-04-08, and the Besselian elements of the eclipses of 2024-04-08, 2027-02-06 and 2027-08-02. They agree within about 3 seconds when the computer’s clock and your site are right. It has not yet been used on a real eclipse: the annular eclipse of 2027-02-06 is its first real test.</p>
<div class="actions" style="margin-top:22px"><a class="ghost" href="${MANUAL}guide/more/#eclipse">Eclipse, in the manual</a><a class="ghost" href="${MANUAL}reference/eclipse-accuracy/">How accurate the eclipse times are</a></div></div>
<figure class="round small">${eclipseArt}</figure></div></div></section>
<section class="sec"><div class="w"><h2>What you need</h2>${needs([
    'A solar filter made for your telescope, or a hydrogen-alpha telescope. <strong>Never point a telescope at the Sun without one.</strong>',
    'An astronomy camera.',
    'A motorised mount, so SkyCtl can hold the Sun.',
    BOX,
  ])}</div></section>
${cta('Sunny tomorrow?', `Install tonight. ${tryLine}`)}` });

pages.push({ path: '/moon/', file: 'moon/index.html', cur: 'moon', mode: 'moon', title: 'The Moon with SkyCtl',
  desc: 'SkyCtl takes your telescope to the Moon, follows it at the Moon’s own rate and records the short frames you stack into a sharp picture.',
  body: `<section class="sec"><div class="w"><div class="mhero"><div class="stack"><h1>The Moon, crater by crater.</h1><p class="lead">SkyCtl follows the Moon at its own rate and records the short frames you stack into a sharp picture.</p><div class="actions"><a class="btn" href="/install/">Install SkyCtl</a><a class="ghost" href="/how-it-works/">See how it works</a></div></div>
<figure class="round">${modeArt.moon}</figure></div></div></section>
${sec('', 'Made for a bright, moving target', `${benefits([
    ['It goes there, and looks twice.', 'Go to Moon turns the mount and follows at the lunar rate. The Moon moves during the slew, so SkyCtl checks where it landed and corrects.'],
    ['It follows the edge.', 'SkyCtl tracks the Moon’s bright edge and follows at the lunar rate. Holding it steady for a long recording is still being tuned: on our last Moon night it wandered in wind. Expect to nudge.'],
    ['From earthshine to the bright edge.', 'Up to six exposures cycle in one recording, for earthshine or a lunar eclipse. A colour camera gives a colour stack.'],
  ])}<div class="actions" style="margin-top:30px"><a class="ghost" href="/features/">All the features</a></div>`, 'band')}
${sec('night', 'Made for the night, too', `<p>The red night theme keeps your eyes adapted at the eyepiece. Here SkyCtl is calibrating on the Moon: the tracker follows its bright edge, the slew pad is one tap away, and each step says in plain words what it is doing.</p><figure class="screen" style="margin-top:28px">${pic('moon-app', 'The SkyCtl screen in the red night theme: the Moon fills the frame with a dashed outline following its bright edge, the Track panel says Tracking, following, and a Calibrating step is running with a Stop calibration button', '(min-width:1160px) 1040px, (min-width:900px) 92vw, 100vw')}<figcaption class="cap">Calibrating on the Moon, in the red night theme.</figcaption></figure>`)}
${sec('stars', 'Lost? Ask the stars', `<p>At night SkyCtl can work out where the telescope points from the stars in one long exposure, and tell the mount. This is new and little tried on a real sky.</p>${more(MANUAL + 'guide/plate-solving/', 'Plate solving, in the manual')}<p class="aside">The sky map comes with SkyCtl: search an object, see when it is up, and go to it after a confirmation. It is new and has been tried on the simulators more than under the sky (<a class="lk" href="/#sky">The sky map</a>).</p>`)}
${sec('', 'What you need', needs(['A telescope. Almost any will do for the Moon.', 'An astronomy camera.', 'A motorised mount, so SkyCtl can follow the Moon.', BOX], 'Moon mode is younger than the Sun modes, and we would love to hear how it goes for you. '), 'band')}
${cta('Clear night coming?', `Install today. ${tryLine}`)}` });

pages.push({ path: '/planetary/', file: 'planetary/index.html', cur: 'planetary', mode: 'planetary', title: 'Planets with SkyCtl: Jupiter, Saturn and Mars',
  desc: 'SkyCtl keeps a planet in a small frame and records thousands of short frames at full speed, from your phone. Raw colour video, or a stack made on the computer.',
  body: `<section class="sec"><div class="w"><div class="mhero"><div class="stack"><h1>Planets, at full frame rate.</h1><p class="lead">Keep Jupiter, Saturn or Mars in a small frame and record thousands of short frames, from your phone.</p><div class="actions"><a class="btn" href="/install/">Install SkyCtl</a><a class="ghost" href="/how-it-works/">See how it works</a></div></div>
<figure class="round">${pic('saturn', 'Saturn with its rings nearly edge-on, small and bright on a black sky', '(min-width:900px) 360px, 80vw', { eager: true })}<figcaption class="cap">Saturn, one frame from a SkyCtl recording. ${PHOTO}</figcaption></figure></div></div></section>
${sec('', 'Small target, small frame, many frames', `${benefits([
    ['It finds the planet and holds it.', 'Pick Mars, Jupiter or Saturn and the mount goes there. SkyCtl finds the planet in the picture and keeps it in place.'],
    ['A small frame for speed.', 'Drag a box around the planet to read less of the sensor, for a much higher frame rate. The histogram is drawn for the planet alone, without the black sky.'],
    ['Raw colour video, or a finished stack.', 'Take the raw video home to AutoStakkert, PIPP or Siril, or let SkyCtl stack it in colour on the computer.'],
  ])}<div class="actions" style="margin-top:30px"><a class="ghost" href="/features/">All the features</a></div><p class="aside">The sky map comes with SkyCtl: search an object, see when it is up, and go to it after a confirmation. It is new and has been tried on the simulators more than under the sky (<a class="lk" href="/#sky">The sky map</a>).</p>`, 'band')}
${sec('focus', 'Sharp before you record', `<p>A planet shows every mistake in the optics. SkyCtl helps you get them right first.</p>${points([
    ['Focus, with a number.', 'Focus assist reads the planet’s edge, its bands and its rings, and says sharper, softer or the same. With an electronic focuser, autofocus does the sweep for you.'],
    ['The right camera for the telescope.', 'The sampling report says in plain words whether your pixels suit your optics, and SkyCtl measures your real focal length from the picture, Barlow included.'],
  ])}<div class="actions" style="margin-top:22px"><a class="ghost" href="/features/#g-focus">Features: focus</a></div>`)}
${sec('phone-night', 'Run it from your phone, in the dark', `<div style="display:flex;flex-wrap:wrap;gap:40px;align-items:center;margin-top:30px">${phoneShot('app-saturn', 'The SkyCtl screen on a phone in the red night theme: Saturn in a small frame with the tracking circles on it, 44 frames per second, and a recording at burst 23 of 30 that ends soon and then sends the mount home', 'Saturn, recording 30 bursts of 100 frames in a small frame at 44 frames per second. The mount goes home when the recording ends.')}<div style="flex:1 1 280px;max-width:34em;color:var(--mu)"><p>A small frame, a few dozen frames every second, and a plan: 30 bursts, one a minute. The recording line says what is happening and what comes next, and when it ends the mount goes home by itself.</p><p style="margin-top:14px">The red theme keeps your eyes dark-adapted, so you can set it up at the eyepiece and check on it from the house.</p></div></div>`)}
${sec('', 'What you need', needs(['A telescope with a long focal length, often with a Barlow lens.', 'An astronomy camera. A colour one is the easy start.', 'A motorised mount, so SkyCtl can follow the planet.', BOX]), 'band')}
${cta('Jupiter is up?', `Install today. ${tryLine}`)}` });

/* DEEP SKY: the coming-soon frame; the list shows only when showDeepSkyPlan is true */
const deepList = [
  ['A night’s plan that runs by itself', 'Targets, filters and exposures in order, and it picks up where it stopped after a power cut.'],
  ['Guiding on stars', 'A guide camera next to the main one, holding the stars round through long exposures.'],
  ['Finding and framing', 'Go to a target, check the stars, centre it.'],
  ['Focus on stars', 'Autofocus that measures the size of the stars.'],
  ['More than one telescope', 'Several computers seen from one screen.'],
  ['A remote observatory', 'Reach the telescope from home, safely.'],
];
pages.push({ path: '/deep-sky/', file: 'deep-sky/index.html', cur: 'deep', mode: 'deep', title: 'Deep sky with SkyCtl: preview',
  desc: 'Deep sky is a preview in SkyCtl: the sky map, single long exposures and plate solving are in. Guiding on stars and a plan for the whole night are being built.',
  body: `<section class="sec"><div class="w"><div class="mhero"><div class="coming"><p class="pill">Preview. Not finished.</p><h1>Deep sky is being built.</h1><p class="lead">The Sun, the Moon and the planets are where SkyCtl is proven today. The first deep-sky pieces are in the package as a preview that you switch on yourself: the sky map, single long exposures, plate solving. Guiding on stars and a plan for the whole night are built on the simulators and are in field tests; they have not yet had a real night. Do not plan a night around it yet.</p></div>
<figure class="round">${modeArt.deep}</figure></div></div></section>
${cfg.showDeepSkyPlan ? sec('', 'What we want to build', `<p>A plan, with no dates. The order can change.</p><ul class="plain" style="margin-top:22px;max-width:56em">${deepList.map(([t, d]) => `<li><strong>${esc(t)}</strong><span class="mu">${esc(d)}</span></li>`).join('')}</ul>`, 'band') : ''}
${sec('', 'Follow along', `<p>The work happens in the open on GitHub. This page changes as the preview grows.</p><div class="actions" style="margin-top:22px"><a class="btn" href="${REPO}">SkyCtl on GitHub</a><a class="ghost" href="/">What SkyCtl does today</a></div>`, cfg.showDeepSkyPlan ? '' : 'band')}` });

/* FEATURES: generated from src/data/features.json. A Read page: two lines per feature and a link to the manual. */
const STAR = '<svg class="star" viewBox="0 0 20 20" aria-hidden="true" focusable="false"><path d="M10 1.800l2.500 5.300 5.700.7-4.200 4 1.100 5.700L10 14.700l-5.100 2.800L6 11.800l-4.200-4 5.700-.7Z"/></svg>';
const GROUP_DOC = { connect: ['reference/hardware/', 'Hardware'], camera: ['guide/camera/', 'Camera tab'], focus: ['guide/camera/#focus-assist', 'Focus assist'], aim: ['guide/aim/', 'Aim tab'], track: ['guide/track/', 'Track tab'], capture: ['guide/record/', 'Record tab'], stacking: ['guide/stacking/', 'Stacking'], eclipse: ['guide/more/#eclipse', 'Eclipse'], safety: ['guide/troubleshooting/', 'Troubleshooting'], remote: ['guide/phone-setup/', 'Phone setup'], software: ['guide/install/', 'Installation guide'] };
const byGroup = (g) => FEATURES.features.filter((f) => f.group === g);
const stars = FEATURES.features.filter((f) => f.star);
const groupName = Object.fromEntries(FEATURES.groups.map((g) => [g.id, g.name]));
const ty = (t) => esc(t).replace(/'/g, '’');
const fRow = (f) => {
  const seen = new Set();
  const links = f.docs.map(docLink).filter(([h]) => !seen.has(h) && seen.add(h)).map(([h, l]) => `<a href="${h}">${l}</a>`).join('');
  return `<li id="${f.id}"><h3>${f.star ? STAR + '<span class="vh">Sets SkyCtl apart: </span>' : ''}${ty(f.name)}</h3><div><p>${ty(f.benefit)}</p><p class="hook">${ty(f.hook)}</p><p class="src">${links}</p></div></li>`;
};
const apartItem = (f) => `<li data-g="${f.group}"><h3><a href="#${f.id}">${ty(f.name)}</a></h3><p>${ty(f.benefit)}</p><p class="hook">${ty(f.star)}</p></li>`;
const half = Math.ceil(stars.length / 2);
const fnav = `<nav class="fnav" aria-label="Feature groups"><a class="chip" href="#apart" data-only="" aria-current="true">Everything <small>${FEATURES.features.length}</small></a>${FEATURES.groups.map((g) => `<a class="chip" href="#g-${g.id}" data-only="${g.id}">${g.short} <small>${byGroup(g.id).length}</small></a>`).join('')}</nav>`;
pages.push({ path: '/features/', file: 'features/index.html', cur: 'features', title: 'Everything SkyCtl does: the feature list',
  desc: 'Every released feature of SkyCtl, grouped from connecting the gear to stacking the result: what you get, how it is done, and the page of the manual that explains it.',
  body: `<section class="sec fhead"><div class="w"><h1>Everything SkyCtl does</h1><p class="lead" style="margin-top:20px">${FEATURES.features.length} features in ${FEATURES.groups.length} groups. Two lines each: what you get, then how it is done. Every feature links to its page of <a class="lk" href="${MANUAL}">the manual</a>, which is the source of truth.</p>
${fnav}</div></section>
<section class="sec band" id="apart"><div class="w"><h2>What sets SkyCtl apart</h2><p>${stars.length} things you will not get in the same form from a deep-sky suite or a planetary capture program. Each name opens its full entry below.</p>
<ul class="apart">${stars.slice(0, half).map(apartItem).join('')}</ul>
<div class="figs">${deskShot(`Holding a Sun that is larger than the frame, by its edge. ${PRACTICE}`)}<figure class="screen">${pic('lanes', 'Two views from one recording: the Sun’s surface in hydrogen-alpha, and the same Sun with the disc hidden so the prominences show', '(min-width:900px) 46vw, 100vw')}<figcaption class="cap">The disc and the prominences from one recording. ${PHOTO}</figcaption></figure></div>
<ul class="apart">${stars.slice(half).map(apartItem).join('')}</ul></div></section>
${FEATURES.groups.map((g) => `<section class="sec fgroup" id="g-${g.id}" data-group="${g.id}"><div class="w"><h2>${esc(g.name)}</h2>
<ul class="frows">${byGroup(g.id).map(fRow).join('\n')}</ul>
<p class="more">More in the manual: <a class="lk" href="${MANUAL}${GROUP_DOC[g.id][0]}">${GROUP_DOC[g.id][1]}</a></p></div></section>`).join('\n')}
<section class="sec band" id="coming"><div class="w"><h2>Coming</h2><p>Not finished. Nothing above depends on it.</p><ul class="plain" style="margin-top:22px;max-width:44em"><li><strong>Deep sky</strong><span class="mu">Galaxies and nebulae. Built on the simulators and in field tests; a preview you switch on. <a class="lk" href="/deep-sky/">Where it stands</a>.</span></li></ul>${more(MANUAL + 'project/roadmap/', 'The roadmap')}</div></section>
${cta('Seen enough?', `Install SkyCtl. ${tryLine}`)}` });

/* FOR TINKERERS */
const TFACTS = [
  ['One engine owns the hardware', 'A single thread holds the camera and the mount. An HTTP handler, the guider and the sequencer all send it commands, so two phones cannot fight over the mount and no device call runs without a deadline.', 'adr/0004-engine-actor-and-transport/'],
  ['One model of where the target is', 'A smoothed centre, radius and drift. The outline, the prominence mask and the guider read the same estimate, so they cannot disagree. No second estimator feeds the screen.', 'reference/tracking-and-guiding/#one-model-of-where-the-sun-is'],
  ['Nothing acts on a single measurement', 'Light under trees can drop a hundredfold in seconds. Edge points are filtered with RANSAC, and a measurement that jumps is set aside until others agree with it.', 'adr/0008-solar-tracking-and-guiding/'],
  ['Raw frames through a shared ring', 'Frames go into a ring in shared memory with a write-behind writer. The stacker, a separate process on its own cores, reads the same ring without a copy.', 'adr/0019-shared-frame-ring/'],
  ['A sequence is a plan on disk', 'The recording plan is saved on the computer before the first burst. After a camera drop, a crash or an update, the numbering continues. A Stop by you is never resumed.', 'adr/0034-persistent-sequences/'],
  ['The computer never depends on the page', 'Every press carries an idempotency key, and a held slew is a lease the page must renew. When the page goes quiet, the computer stops the axis by itself.', 'adr/0057-the-box-never-depends-on-a-connected-client/'],
];
const TAGS = [['read', 'Never changes anything.'], ['debug', 'Read-only diagnostics.'], ['settings', 'Changes a configuration that can be changed back, and interrupts nothing.'], ['session', 'Starts, stops or interrupts something: a recording, tracking, a connection.'], ['moves', 'Moves the mount or the focuser, syncs the mount, or switches the cooler.'], ['destructive', 'Deletes files, or arms a power-off.']];
pages.push({ path: '/tinkerers/', file: 'tinkerers/index.html', cur: 'tinkerers', title: 'SkyCtl for tinkerers: the API, the MCP server and the architecture',
  desc: 'SkyCtl is MIT licensed (the vendor libraries and sky data keep their own licences), documented and scriptable: an HTTP API with a safety tag on every operation, an MCP server that is read-only by default, and simulators for every device.',
  body: `<section class="sec"><div class="w"><h1>For people who open the bonnet</h1><p class="lead" style="margin-top:20px">SkyCtl is open, documented and scriptable, and you can run all of it without a telescope. MIT licensed. Rust for the server, React for the screen, one repository.</p>
<div class="actions" style="margin-top:26px"><a class="btn" href="${REPO}">SkyCtl on GitHub</a><a class="ghost" href="${MANUAL}project/architecture/">Architecture, in the manual</a></div></div></section>
<section class="sec band" id="architecture"><div class="w"><h2>One engine, one model, two programs</h2>
<div class="split"><div class="art pad">${archArt}</div><p class="body">The recorder and the stacker are separate programs that share a ring of frames in memory. The phone is a web page served by the computer: it shows and asks, and the computer carries on without it.</p></div>
<ul class="tfacts">${TFACTS.map(([t, d, doc]) => `<li><h3>${t}</h3><p>${d}</p><p class="src"><a href="${MANUAL}${doc}">${doc.startsWith('adr/') ? 'The decision' : 'Tracking and guiding'}</a></p></li>`).join('')}</ul>
${more(MANUAL + 'adr/', 'Every design decision, written down')}</div></section>
<section class="sec" id="api"><div class="w"><h2>An API with safety tags</h2><p>Everything the screen does is an HTTP call. The computer serves an OpenAPI description of every operation, and each one carries a tag that says what it can do.</p>
${cmd('curl http://astropi.local:8080/api/status          # the whole state, as JSON\ncurl http://astropi.local:8080/api/openapi.json    # every operation, with its safety tag')}
<dl class="tags">${TAGS.map(([t, d]) => `<div><dt><code>${t}</code></dt><dd>${d}</dd></div>`).join('')}</dl>
<div class="actions" style="margin-top:26px"><a class="ghost" href="${MANUAL}reference/api/">The API reference</a></div></div></section>
<section class="sec band" id="ai"><div class="w"><h2>AI-friendly, with the brakes on</h2><p>A small MCP server turns the API description into tools for an assistant: one tool per operation.</p>
${points([
    ['It only looks, until you say otherwise.', 'By default an assistant gets the <code>read</code> and <code>debug</code> tools. It can see everything and change nothing. Ask it why the recording stopped.'],
    ['You open the rest on purpose.', 'Settings, the session, the mount and deleting are each allowed by name. A tool that is not offered cannot be called, and anything that acts needs the computer’s password.'],
    ['The computer still refuses what is unsafe.', 'Its own rules apply to every caller: nothing moves the focuser, the wheel or the rotator under a recording.'],
  ])}
${cmd('python3 scripts/skyctl-mcp.py --url http://astropi.local:8080                 # read and debug only\npython3 scripts/skyctl-mcp.py --url http://astropi.local:8080 --allow settings')}
<div class="actions" style="margin-top:22px"><a class="ghost" href="${MANUAL}reference/agents/">Agents, in the manual</a></div></div></section>
<section class="sec" id="simulators"><div class="w"><h2>Run it on your laptop</h2><p>Every device has a simulator: a Sun, a Moon, a planet, a cooled colour camera, a mount, a focuser, a filter wheel, a rotator and a flat cover.</p>
${cmd(`git clone ${REPO} && cd skyctl\ncd web && npm install && npm run build && cd ..\ncargo run --release -p skyctl-server        # http://localhost:8080`)}
<p class="body">Open the simulated camera, connect the simulator mount and start tracking. Then try the eclipse rehearsal: a simulated Moon crosses the simulated Sun through the real tracker and guider.</p>
<div class="actions" style="margin-top:22px"><a class="ghost" href="${MANUAL}project/development/">Development guide</a></div></div></section>
<section class="sec band" id="hardware"><div class="w"><h2>Own something we have not tried?</h2><p>Your mount or camera can make SkyCtl better. The checklist says what still needs a real device, and how to check it.</p>
<div class="actions" style="margin-top:22px"><a class="btn" href="${MANUAL}project/hardware-checklist/">The hardware checklist</a><a class="ghost" href="${REPO}/issues">Open an issue</a></div></div></section>` });

/* INSTALL */
pages.push({ path: '/install/', file: 'install/index.html', cur: 'install', title: 'Install SkyCtl: Raspberry Pi, Linux, macOS or Windows',
  desc: 'Install SkyCtl on a Raspberry Pi, a Linux computer, a Mac with Apple silicon or a Windows PC, then open it on that computer or your phone.',
  body: `<section class="sec"><div class="w read"><h1>Install SkyCtl</h1><p class="lead" style="margin-top:20px">SkyCtl runs on the computer at your telescope, and your phone can be its screen. Choose that computer, get <a class="lk" href="#apps">the phone app</a> (beta), or read about <a class="lk" href="#ready-image">a ready system</a> for a Raspberry Pi, in development. Not sure you have the right gear? See <a class="lk" href="/hardware/">what you need</a>.</p>${installSection('h2')}
<div id="apps" style="margin-top:48px;border-top:1px solid var(--rule);padding-top:6px"><h2 class="ph2">The phone and tablet apps (beta)</h2>
<p>SkyCtl also has an app for the iPhone and iPad and another for Android. Both are <strong>betas</strong>. They are a tidy way to open your SkyCtl computer from the phone: they find it on your network, remember it, also by its Tailscale address, and show its page. <strong>They need a SkyCtl computer that is already running</strong> (above); on their own they do nothing. You can always open the same page in a browser instead.</p>
<div class="warn"><p><strong>Not in the stores yet.</strong> The iPhone and iPad app is coming to TestFlight as a public beta; the Android app is a file you download from GitHub. Some things are not tried yet on real equipment, for example scanning a QR code on every model. <a class="lk" href="${MANUAL}guide/remote-control-apps/">What they do and do not do</a></p></div>
<h3>iPhone and iPad</h3>
<p class="need"><strong>You need:</strong> iOS or iPadOS 17 or later.</p>
<ol class="steps">
<li><div><h3>Install TestFlight</h3><p>Get Apple’s free <em>TestFlight</em> app from the App Store.</p></div></li>
<li><div><h3>Open the beta link</h3>${TESTFLIGHT_URL ? `<p class="actions dl"><a class="btn" href="${TESTFLIGHT_URL}">Join the iPhone and iPad beta</a></p><p>Open it on the phone or iPad.</p>` : `<p><strong>iPhone and iPad: public beta on TestFlight, link coming soon.</strong> It needs Apple’s one-time review of the first public beta.</p>`}</div></li>
<li><div><h3>Install</h3><p>In TestFlight tap <em>Install</em>. TestFlight updates the app by itself when a new beta is out.</p></div></li>
</ol>
<h3>Android</h3>
<p class="need"><strong>You need:</strong> Android 13 or later. It is not in Google Play.</p>
<ol class="steps">
<li><div><h3>Download the APK</h3><p class="actions dl"><a class="btn" href="${ANDROID_URL}">Download the Android beta</a></p><p>The first beta is out. On the releases page, on the phone, take <code class="ic">SkyCtl-&lt;version&gt;-Android.apk</code> from the newest release (its <code class="ic">SHA256SUMS</code> file lets you check it).</p></div></li>
<li><div><h3>Allow the install</h3><p>Open the file. If Android asks, allow <em>Install unknown apps</em> for the browser you used, go back and tap <em>Install</em>, then <em>Open</em>.</p></div></li>
<li><div><h3>Update</h3><p>The app does not check for updates itself. Download the newest APK the same way and open it: it installs over the old one and keeps your boxes.</p></div></li>
</ol>
<h3>Connect to your computer</h3>
<p>Open the app and pick your computer from the list, or add it by name, IP address, Tailscale name (<code class="ic">….ts.net</code>) or QR code from SkyCtl. A Mac or Windows computer does not announce itself, so add that one by address or QR code. The phone must be on the same network, or on Tailscale. The app shows the computer’s own page, so it changes with SkyCtl, not with the store.</p>
<p class="mu">Android cannot yet save a file that the page makes itself (the horizon editor’s export): use a browser for that.</p>
<p class="more"><a class="lk" href="${MANUAL}guide/remote-control-apps/">The long version, with connecting and troubleshooting</a></p></div>
<div id="ready-image" style="margin-top:48px;border-top:1px solid var(--rule);padding-top:6px"><h2 class="ph2">Or start from a ready system: SkyCtl OS</h2><p>Besides installing the package, a ready image called <strong>SkyCtl OS</strong> is being made, with SkyCtl already installed. SkyCtl Imager is the program that will write it from another computer onto a box and check it. Beta 4 is out, with the window app and the command-line tool; only part of it has run on real equipment (see its page). The Raspberry Pi and the ASIAIR Plus (the kind built on a Raspberry Pi CM4) are in testing.</p><p class="actions dl"><a class="btn" href="${IMAGER_PAGE}">About SkyCtl Imager</a> <a class="ghost" href="https://github.com/skyctl-space/skyctl-imager/releases/tag/v0.1.0-beta.4">Download the beta</a> <a class="ghost" href="https://github.com/skyctl-space/skyctl-imager">Source code</a></p><p class="mu">SkyCtl is an independent project, not affiliated with or endorsed by the makers of the products it works with. All product names and trademarks belong to their owners.</p></div>
<p class="more">New to SkyCtl? <a class="lk" href="${MANUAL}guide/getting-started/">Getting started</a> walks through a first session. Coming from a version before 0.25? <a class="lk" href="/404.html">Read the move notes</a>.</p></div></section>
<section class="sec band" id="try"><div class="w read"><h2>Try it without hardware</h2><p>An installed SkyCtl always lists a simulated camera and a simulated mount, so you can learn the screen indoors. To run it from the source on any computer:</p>
${cmd(`git clone ${REPO} && cd skyctl\ncd web && npm install && npm run build && cd ..\ncargo run --release -p skyctl-server        # http://localhost:8080`)}</div></section>
<section class="sec" id="report"><div class="w read"><h2>Something not working?</h2><p>Gather what we need into one file: on a Raspberry Pi or Linux run ${ic('skyctl-diag')}; on macOS or Windows choose <em>Save diagnostics...</em> in the SkyCtl menu in the menu bar or near the clock. Then <a class="lk" href="${REPO}/issues/new">tell us on GitHub</a>.</p></div></section>` });

/* WHAT YOU NEED (hardware): kinds of gear, never models. The manual holds the list. */
const gear = (art, t, d) => `<li><span class="art">${art}</span><strong>${t}</strong><span>${d}</span></li>`;
pages.push({ path: '/hardware/', file: 'hardware/index.html', cur: 'hardware', title: 'What you need to run SkyCtl',
  desc: 'A small computer, an astronomy camera, a motorised mount and your phone. The kinds of gear SkyCtl works with, and where to find the full list.',
  body: `<section class="sec"><div class="w"><h1>What you need</h1><p class="lead" style="margin-top:20px">A small computer, a camera, a mount and the phone in your pocket. If you already image with a telescope, you probably own most of it.</p>
<ul class="gear">
${gear(gearArt.computer, 'A small computer', 'A Raspberry Pi, or a mini PC or old laptop running Linux. It stays at the telescope. There are apps for Windows and for Apple silicon Macs.')}
${gear(gearArt.camera, 'An astronomy camera', 'ZWO, Player One, ToupTek and QHY. SVBONY is experimental.')}
${gear(gearArt.mount, 'A motorised mount', 'ZWO, iOptron and Sky-Watcher mounts, and OnStep controllers. Celestron is experimental: Go to and tracking, no guiding. No mount? You can still record.')}
${gear(gearArt.drive, 'A drive', 'A USB stick or SSD for the recordings.')}
${gear(gearArt.extras, 'Extras, if you have them', 'Electronic focusers, filter wheels, a rotator and a flat cover are optional.')}
${gear(gearArt.phone, 'Your phone', 'Or a tablet or laptop. Anything with a browser.')}
</ul>
<p class="more">Looking for your exact model? <a class="lk" href="${HW_DOC}">The manual lists the devices</a> and says which ones have been tried on a real telescope. SkyCtl builds on the makers’ latest SDKs. If your hardware does not work, <a class="lk" href="${REPO}/issues/new/choose">open a bug on GitHub</a>: every report helps. Want a feature that isn’t supported? <a class="lk" href="${REPO}/issues/new/choose">Open a feature request!</a></p>
<p class="aside">No hardware yet? SkyCtl comes with simulators for every device, and they come with every install. <a class="lk" href="/install/#try">Try it without hardware</a>.</p></div></section>
${cta('Got the gear?', `Install SkyCtl. ${tryLine}`)}` });

/* CONTACT: a small form to a form service; the address of the maintainer is never in the page or the repository. */
const TOPICS = [['question', 'A question'], ['hardware', 'Hardware that does not work'], ['press', 'Press or outreach'], ['other', 'Something else']];
const ISSUE_NEW = REPO + '/issues/new/choose';
const contactForm = CT_ON ? `<form id="contact-form" class="cform" method="post" action="${esc(CT_ENDPOINT)}" data-honeypot="${CTSET.honeypot}" data-subject="${CTSET.subject}">
${CTSET.keyField ? `<input type="hidden" name="${CTSET.keyField}" value="${esc(CT_KEY)}">` : ''}
<input type="hidden" name="${CTSET.subject}" value="Message from the SkyCtl site">
${CTSET.needsKey ? `<input type="hidden" name="redirect" value="${cfg.siteOrigin}/contact/sent/">` : `<input type="hidden" name="_next" value="${cfg.siteOrigin}/contact/sent/">`}
<div class="fld"><label for="c-name">Your name <span class="opt">(optional)</span></label><input id="c-name" name="name" type="text" autocomplete="name" maxlength="120"></div>
<div class="fld"><label for="c-email">Your email <span class="opt">(optional)</span></label><input id="c-email" name="email" type="email" autocomplete="email" maxlength="200" aria-describedby="c-email-h"><p id="c-email-h" class="hint">Without an email address we cannot answer you.</p></div>
<div class="fld"><label for="c-topic">What is it about?</label><select id="c-topic" name="topic" aria-describedby="c-topic-h">${TOPICS.map(([v, l]) => `<option value="${v}">${l}</option>`).join('')}</select><p id="c-topic-h" class="hint">Hardware that does not work: please <a class="lk" href="${ISSUE_NEW}">open an issue on GitHub</a> first, so others with the same gear can help and see the answer.</p></div>
<div class="fld"><label for="c-msg">Your message</label><textarea id="c-msg" name="message" rows="7" required minlength="5" maxlength="3000" aria-describedby="c-msg-h"></textarea><p id="c-msg-h" class="hint">Up to 3000 characters.</p></div>
<div class="hp" aria-hidden="true"><label for="c-hp">Leave this empty</label><input id="c-hp" name="${CTSET.honeypot}" type="checkbox" tabindex="-1" value="1"></div>
<div class="actions"><button class="btn" type="submit">Send the message</button></div>
<div id="contact-status" class="cstat" role="status" aria-live="polite"></div>
</form>` : `<p class="cnote" role="status">The contact form is not switched on yet. Please <a class="lk" href="${ISSUE_NEW}">open a GitHub issue</a> instead.</p>`;
pages.push({ path: '/contact/', file: 'contact/index.html', cur: 'contact', title: 'Contact SkyCtl',
  desc: 'Write to the SkyCtl maintainer. For bugs and feature requests, open a GitHub issue so others can help.',
  head: CT_ON ? `<meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self' ${CT_HOST}; form-action 'self' ${CT_HOST}; base-uri 'none'; object-src 'none'">` : '',
  body: `<section class="sec"><div class="w cw"><h1>Contact</h1><p class="lead" style="margin-top:20px">Want to reach us? Write here. For bugs and feature requests, please use GitHub instead: others can help, and the answer helps the next person.</p>
<div class="actions" style="margin-top:22px"><a class="btn" href="${ISSUE_NEW}">Open a GitHub issue</a><a class="ghost" href="${MANUAL}">Read the manual</a></div>
<h2 style="margin-top:48px;font-size:1.9rem">Send a message</h2>
${contactForm}
<p class="aside">Your message is sent to the maintainer through a form service${CT_ON ? ` (${CT_HOST.replace('https://', '')})` : ''}. This site keeps nothing, sets no cookies and does no tracking. For bugs and feature requests please use <a class="lk" href="${ISSUE_NEW}">GitHub issues</a> so others can help.</p></div></section>` });
pages.push({ path: '/contact/sent/', file: 'contact/sent/index.html', cur: 'contact', noindex: true, title: 'Message sent: SkyCtl',
  desc: 'Your message was sent.',
  body: `<section class="sec"><div class="w cw"><h1>Thank you</h1><p class="lead" style="margin-top:20px">Your message was sent. If you left an email address, we will answer there.</p><div class="actions" style="margin-top:26px"><a class="btn" href="/">Back to SkyCtl</a></div></div></section>` });

/* SUPPORT: where to get help, and a short FAQ for the phone apps (App Store Connect asks for a support address). */
const IOS_REPO = 'https://github.com/skyctl-space/skyctl-ios';
const ANDROID_REPO = 'https://github.com/skyctl-space/skyctl-android';
const sh2 = (id, t) => `<h2 id="${id}" style="margin-top:48px;font-size:1.9rem">${t}</h2>`;
const sq = (q, a) => `<h3 style="margin-top:28px">${q}</h3>${a}`;
pages.push({ path: '/support/', file: 'support/index.html', cur: '', title: 'Support: SkyCtl',
  desc: 'How to get help with SkyCtl and the SkyCtl apps for iPhone, iPad and Android: GitHub issues, the contact form, the manual, and answers to the questions people ask first.',
  body: `<section class="sec policy"><div class="w cw"><h1>Support</h1>
<p class="lead" style="margin-top:20px">SkyCtl is built by a small open-source team. Most questions are answered in the manual; if yours is not, write to us and we will look at it.</p>

${sh2('help', 'How to get help')}
<ul>
<li><strong>The manual</strong> has a guide for every screen and a page for every kind of trouble: <a class="lk" href="${MANUAL}">open the manual</a>. The page about <a class="lk" href="${MANUAL}guide/remote-control-apps/">the apps for iPhone, iPad and Android</a> says how they find a box. The <a class="lk" href="/install/">install guide</a> says how to set a box up.</li>
<li><strong>A problem with the SkyCtl app on a computer or a Raspberry Pi</strong> (or a camera or mount that does not work): <a class="lk" href="${ISSUE_NEW}">open an issue on skyctl</a>. Say which model you have; others with the same gear can then find the answer.</li>
<li><strong>A problem with the iPhone and iPad app</strong>: <a class="lk" href="${IOS_REPO}/issues/new">open an issue on skyctl-ios</a>. Please say the iOS version, the app version (TestFlight or the App Store shows it) and whether the same page opens in Safari.</li>
<li><strong>A problem with the Android app</strong>: <a class="lk" href="${ANDROID_REPO}/issues/new">open an issue on skyctl-android</a>.</li>
<li><strong>Anything else</strong>, or if you would rather not use GitHub: <a class="lk" href="/contact/">the contact form</a>. Leave an email address, or we cannot answer.</li>
</ul>
<p>Please do not put passwords, your site's coordinates or other private details in a public issue.</p>

${sh2('apps', 'Questions about the iPhone and iPad app')}
<p>The app is the remote control for a SkyCtl box, the computer at your telescope (a Raspberry Pi, a Linux computer, or SkyCtl on a Mac or a Windows PC). It needs a box that is already running.</p>
${sq('The app does not find my box', `<p>Check these, in this order.</p>
<ul>
<li>The iPhone or iPad must be on the <strong>same Wi-Fi network</strong> as the box (or on the box’s own hotspot). A guest network, or mobile data, cannot see it.</li>
<li>When iOS asks whether SkyCtl may find devices on your local network, answer <strong>Allow</strong>. If you said no, open Settings, Privacy &amp; Security, Local Network, and switch SkyCtl on.</li>
<li>Make sure the box is on and has finished starting (a Raspberry Pi takes about a minute).</li>
<li>Some routers stop devices from seeing each other (“client isolation” or “AP isolation”). Turn that off, or use the box’s own hotspot.</li>
<li>SkyCtl on a Mac or a Windows computer does not announce itself. Add it with the <strong>+</strong> button, by its address or by the QR code that SkyCtl shows in Settings.</li>
</ul>`)}
${sq('Do both have to be on the same network?', `<p>At home or in the field, yes: the app talks to the box directly over your local network, and nothing goes through our servers. To reach a box from somewhere else, install Tailscale on the box and on the iPhone, connect both, and add the box by its Tailscale name (ending in <code>.ts.net</code>): <a class="lk" href="${MANUAL}guide/remote-access/">Remote access with Tailscale</a>.</p>`)}
${sq('How do I use the box’s own hotspot?', `<p>A SkyCtl box can make its own Wi-Fi network for use in the field, where there is no router. Turn it on in the box’s Settings, Wi-Fi (<a class="lk" href="${MANUAL}guide/hotspot/">Field networking</a>). Then on the iPhone open Settings, Wi-Fi, and join the hotspot by the name and password shown there (the box can show a QR code that joins it). Open SkyCtl: the box appears in the list. iOS may say “No Internet Connection”: that is expected, the hotspot reaches only the box.</p>`)}
${sq('It asks for a password', `<p>The box has a password, set in its Settings, Security. The app never stores it: type it on the box’s own sign-in page when it shows up, and choose “Remember this phone” if the phone is yours. To add a phone without typing a password, open Settings, Security on another device that is already signed in, and scan the pairing QR code with <strong>+</strong>, Scan a QR code. If you forgot the password, see <a class="lk" href="${MANUAL}guide/passwords-and-devices/">Passwords, devices and who can do what</a>, section “If you forget it”.</p>`)}
${sq('A box I added before does not open', `<p>Its address may have changed (a router gives out new addresses). The app keeps every address a box has and tries them all; if none answers, remove the box (open it in the list, Details, Forget this box) and add it again.</p>`)}
${sq('What does the app send about me?', `<p>Nothing. It talks only to the boxes you add. The <a class="lk" href="/privacy/#mobile">privacy page</a> lists everything.</p>`)}
</div></section>` });

/* PRIVACY: what each product sends, to whom, and what stays on your own hardware. Every line is backed by the code (the pull request that added it lists
   the file and line for each). When a product starts sending something new, this page changes in the same pull request, with a new date. */
const PRIV_UPDATED = '2027-01-02';
const ph2 = (id, t) => `<h2 id="${id}" style="margin-top:48px;font-size:1.9rem">${t}</h2>`;
const ph3 = (t) => `<h3 style="margin-top:28px">${t}</h3>`;
pages.push({ path: '/privacy/', file: 'privacy/index.html', cur: '', title: 'Privacy: SkyCtl',
  desc: 'What SkyCtl, SkyCtl Imager, the SkyCtl apps and this site send, to whom, and what stays on your own hardware. No accounts, no analytics, no telemetry.',
  body: `<section class="sec policy"><div class="w cw"><h1>Privacy</h1>
<p class="lead" style="margin-top:20px">SkyCtl runs on your own hardware, and your pictures, your site and your settings stay there. This page says exactly what leaves your computer or phone, and where it goes.</p>
<p class="mu" style="margin-top:14px">Last updated: ${PRIV_UPDATED}</p>

${ph2('who', 'Who we are')}
<p>SkyCtl is an open-source project, run by its maintainers in the <a class="lk" href="https://github.com/skyctl-space">skyctl-space organisation on GitHub</a>. This page covers the SkyCtl app (on a Raspberry Pi, a Linux computer, Windows or macOS), SkyCtl OS and Nightbase, SkyCtl Imager, the SkyCtl apps for iPhone, iPad and Android, and this website. To reach us, use <a class="lk" href="/contact/">the contact page</a> or <a class="lk" href="${REPO}/issues">GitHub issues</a>.</p>

${ph2('short', 'The short version')}
<ul>
<li>No accounts. You never sign up with us, and we have no user database.</li>
<li>No analytics, no telemetry, no crash reports, no advertising. None of our products reports how you use it.</li>
<li>Your recordings, your site (where your telescope is), your logs and your passwords stay on your own hardware. We never receive them unless you send them to us yourself.</li>
<li>What does go out over the internet is listed below: looking for updates, downloads you ask for, and a few services you switch on yourself.</li>
</ul>

${ph2('app', 'The SkyCtl app')}
<p>The app runs on a computer at your telescope. You open its page from a phone or a computer on the same network. The page loads nothing from any other site: no fonts, scripts or pictures from elsewhere.</p>
${ph3('What it sends by itself')}
<ul>
<li><strong>Looking for updates, once a day.</strong> You can switch this off in Settings. On a Raspberry Pi or a Linux computer it asks our package repository, ${ic('apt.skyctl.app')}, for the list of versions, and fetches the release notes from there. The Windows and macOS apps ask GitHub for the list of releases. These requests carry no information about you or your equipment, but like any web request they show your IP address to the server.</li>
</ul>
${ph3('What it sends only when you ask')}
<ul>
<li><strong>Installing an update</strong> downloads it from GitHub (on Linux through ${ic('apt.skyctl.app')}).</li>
<li><strong>Plate-solving index files</strong> are downloaded from astrometry.net (${ic('data.astrometry.net')}) when you set up plate solving.</li>
<li><strong>The colour sky picture</strong> on Windows is downloaded from GitHub when you install or when you choose to in Settings.</li>
<li><strong>Using your phone’s location for your site.</strong> The box opens a small page of this project so the phone can share its position. The position travels back to your box inside the address (after the ${ic('#')}), which browsers never send to a server, so our host never sees it.</li>
<li><strong>Alerts to your phone</strong> (off until you switch them on). When a night run needs you, the box sends a short message (a title and a line of text about the run) to a push service: ntfy (${ic('ntfy.sh')}) by default, or a server of your own. The message goes through that service, which has its own privacy policy.</li>
<li><strong>Remote access through Tailscale</strong> (only if you install and sign in to Tailscale). Tailscale connects your own devices to each other. Your Tailscale account is with Tailscale, under its own privacy policy.</li>
<li><strong>The Secure address</strong> (off until you switch it on). To give your box a trusted https address, the box registers with the project’s small name service at ${ic('skyctl.link')} (run on Cloudflare). It sends a random id, a public key and your box’s private network address (such as ${ic('192.168.1.20')}), which is then published in public DNS under that random name. The box gets its certificate from Let’s Encrypt, with no email address; like every public certificate, its name is recorded in public certificate logs. While it waits for the certificate, the box looks the name up through Cloudflare’s and Google’s public DNS resolvers.</li>
</ul>
<p>Other SkyCtl computers that you pair with yours talk to each other directly on your network. An AI assistant connection for SkyCtl is planned and not yet part of the app; this page will say what it sends before it is released.</p>
${ph3('What stays on your computer')}
<p>Your recordings, calibration files, site coordinates, equipment settings, session logs, the list of devices you let in, and a security log of sign-ins and changes (with the address of the device that made them). Your password is stored only as a salted hash. None of it is sent anywhere. If something goes wrong, the app can make a diagnostic file for you to send us; it removes your site, passwords and serial numbers, and it is sent only if you attach it to an issue or email it yourself.</p>

${ph2('os', 'SkyCtl OS and Nightbase')}
<p>SkyCtl OS is a ready system for a Raspberry Pi or a supported box, built on Nightbase. Like any Debian or Raspberry Pi OS system, it sets its clock from public internet time servers and uses the standard package archives of its operating system when it updates; SkyCtl OS also uses ${ic('apt.skyctl.app')}. It announces its name on your local network (${ic('.local')}, mDNS) so phones and computers can find it, and it can run its own Wi-Fi hotspot, with the name and password you chose, for use in the field. It sends nothing about you to the project.</p>

${ph2('imager', 'SkyCtl Imager')}
<p>SkyCtl Imager prepares a memory card or a box’s internal storage. It asks GitHub for the list of SkyCtl OS and Nightbase releases and downloads the one you choose. To start some boards over USB it downloads small boot files from GitHub (Raspberry Pi’s own ${ic('usbboot')} files, and for the ASIAIR Plus RK3568 a loader file from another open-source project’s repository on GitHub), each checked against a fixed checksum.</p>
<p>Everything else stays on your computer: the library folder you choose (with the backups it makes of your own device, which can include the system that came on it), and the settings it remembers for next time (time zone, country, hotspot name, host name, SSH public keys, folders). It never remembers a password. The settings it writes to the card for the first start (your hotspot name and password, the host name, a hashed login password, your SSH public key) go only onto that card, and the system erases them after it has applied them.</p>

${ph2('mobile', 'The apps for iPhone, iPad and Android')}
<p>The apps find SkyCtl boxes on your local network, remember the boxes you added, and show each box’s own page. They talk only to your boxes: on your network, through your Tailscale network, or at the box’s Secure address. The list of boxes holds no password. The camera is used only to scan a QR code that a box shows. Your location is read only when you ask your box to use this device’s location, and it goes only to your box. Files you download from a box (a picture, a recording) are saved on your phone or tablet, and only you choose where they go next, through the system share sheet (Files, Photos, AirDrop and so on). The apps collect no data, have no analytics, crash reporting or tracking, and contain no third-party services.</p>
<p><strong>The news feed (iPhone and iPad app, off until you say yes).</strong> On the first start the app asks whether it may show SkyCtl news. Only if you answer yes, it fetches one small file, ${ic('skyctl.app/news.json')}, at most once a day, with a plain request that carries no cookie, no identifier and nothing about you or your boxes (the app’s name and version are the only details, in the request’s User-Agent line). Like any web request it shows your IP address to our host (see the website section below). You can turn it off in the app’s menu, which also deletes its copy of the file. The news items only link out to a page when you tap them. The Android app has no news feed.</p>

${ph2('site', 'This website and the contact form')}
<p>This site is plain pages, hosted on GitHub Pages and served through Cloudflare. It sets no cookies, runs no analytics and loads nothing from other sites: the fonts and pictures are all here. GitHub and Cloudflare, like any web host, see the IP address and browser details of each request: see <a class="lk" href="https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement">GitHub’s privacy statement</a> and <a class="lk" href="https://www.cloudflare.com/privacypolicy/">Cloudflare’s privacy policy</a>.</p>
<p>The <a class="lk" href="/contact/">contact form</a> sends what you type (your name and email if you give them, the topic and your message) to the maintainers by email through a form service, Web3Forms (${ic('api.web3forms.com')}). Your name and email are optional; without an email we cannot answer. We use what you send only to read and answer your message. An issue you open on GitHub is public, and GitHub’s own terms apply to it.</p>
<p>Our manual and source code live on GitHub, and links from this site to GitHub, the camera makers or other sites take you to pages with their own policies.</p>

${ph2('yours', 'Data on your own hardware')}
<p>What SkyCtl keeps is on your computer, your drive, your card and your phone, under your control. You can copy it, move it or delete it at any time, and removing the app or erasing the drive removes it. Because we never receive it, we cannot see it, lose it or hand it over.</p>

${ph2('children', 'Children')}
<p>SkyCtl is not made for children and collects no personal information from anyone, children included.</p>

${ph2('changes', 'Changes to this page')}
<p>When one of our products starts sending something new, we change this page before that version is released, and update the date at the top. The history of this page is public in <a class="lk" href="${REPO}/commits/main/site/landing/src/build.mjs">the project’s repository</a>.</p>

${ph2('contact', 'How to reach us')}
<p>Questions about privacy: write through <a class="lk" href="/contact/">the contact page</a>, or <a class="lk" href="${ISSUE_NEW}">open an issue on GitHub</a>.</p></div></section>` });

// 404 / moved
pages.push({ path: '/404.html', file: '404.html', cur: '', noindex: true, title: 'RustFlare is now SkyCtl',
  desc: 'RustFlare has a new name, SkyCtl, and a new home. How to move your Raspberry Pi or Linux computer in one go, and how to go back.',
  body: `<section class="sec"><div class="w" style="max-width:860px"><h1>RustFlare is now SkyCtl</h1>
<p class="lead" style="margin-top:20px">You followed an old address, or this page does not exist. The program is the same; it has a new name and a new home: <a class="lk" href="${REPO}">${REPO.replace('https://', '')}</a>. Your settings, guiding calibration, pointing offset, calibration masters and recordings are kept, and nothing on your capture drive is moved or renamed (it keeps its <code>rustflare</code> folder).</p>
<h2 style="margin-top:48px;font-size:1.9rem">If your Pi or computer still runs 0.24 or older</h2>
<p>A computer that still runs version 0.24 or older cannot jump straight to the current version. Install 0.26 first, then update as usual: <a class="lk" href="${MANUAL}guide/updating/">the steps, in the manual</a>. Your settings, calibration and recordings are kept, and nothing on your capture drive is moved or renamed (it keeps its <code>rustflare</code> folder). Do it once, when no recording is running.</p>
<p>For a new install, or an update of a computer that already runs SkyCtl, use <a class="lk" href="/install/">the install page</a>. After the move, check ${ic('systemctl is-active skyctl')} (it says <code>active</code>) and open the same address as before, ${ic('http://<your-pi>.local:8080')}. If you had a password, the browser asks for it once more. On an iPhone, delete the Home Screen icon and add it again to see the new name.</p>
<p>Tell us what you saw: ${ic('sudo skyctl-diag')} makes one file to send.</p>
<div class="actions" style="margin-top:32px"><a class="btn" href="/">Go to SkyCtl</a><a class="ghost" href="${MANUAL}guide/updating/">Read the update notes</a><a class="ghost" href="${MANUAL}">The manual</a></div>
<p class="mu" style="margin-top:28px">Old GitHub links to the repository redirect by themselves. This page stands in for the old manual and apt addresses, which GitHub does not redirect.</p></div></section>` });

/* ---------- write ---------- */
// The assets go out first: every page then asks for each one by the hash of what is in it (lib/version.mjs).
fs.mkdirSync(dist, { recursive: true });
fs.copyFileSync(path.join(here, 'site.css'), path.join(dist, 'site.css'));
fs.copyFileSync(path.join(here, 'site.js'), path.join(dist, 'site.js'));
fs.copyFileSync(path.join(here, 'mark-small.svg'), path.join(dist, 'favicon.svg')); // the small-size variant of the badge: header, footer, tab icon (src/mark.svg is the full badge, used for the touch icon and the share card)
// Fixed files that are not generated (the fonts and the licence text): src/static/ is copied as it is.
fs.cpSync(path.join(here, 'static'), dist, { recursive: true });
const stamp = versioner(dist);
for (const p of pages) {
  const out = path.join(dist, p.file);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, stamp(page(p)));
}
const urls = pages.filter((p) => !p.noindex);
fs.writeFileSync(path.join(dist, 'sitemap.xml'), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.map((p) => `  <url><loc>${cfg.siteOrigin}${p.path}</loc><lastmod>${cfg.builtOn}</lastmod></url>`).join('\n')}\n</urlset>\n`);
fs.writeFileSync(path.join(dist, 'robots.txt'), `User-agent: *\nAllow: /\n\nSitemap: ${cfg.siteOrigin}/sitemap.xml\n`);
fs.writeFileSync(path.join(dist, '.nojekyll'), '');
console.log('built', pages.length, 'pages');
