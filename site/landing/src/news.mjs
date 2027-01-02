// The apps' opt-in news feed (docs/adr/0104): reads src/data/news.json, checks every item, and returns the text of /news.json.
// The apps show these fields as plain text and open `url` in the browser on a tap; they never render HTML. The checks here keep the
// file small and boring, and the apps check again (length, https, the hosts below) because a file on the internet is only text.
//
// Schema, version 1 (what the apps read):
//   { "version": 1, "updated": "YYYY-MM-DD", "items": [ { "id", "date", "title", "summary", "url", "min_app_version"? } ] }
//   id:      [a-z0-9][a-z0-9.-]{0,63}, unique (an app may remember which ids it has shown)
//   date:    YYYY-MM-DD, newest first
//   title:   plain text, at most 80 characters;  summary: plain text, at most 280
//   url:     https only, on skyctl.app, skyctl.space or github.com (the apps refuse any other host)
//   min_app_version: optional "X.Y.Z"; an app older than that skips the item
// Unknown fields are ignored by the apps, so a later field is added without a new version number.

export const NEWS_HOSTS = ['skyctl.app', 'skyctl.space', 'github.com'];
const MAX_ITEMS = 20;

export function buildNews(src) {
  const fail = (m) => { throw new Error(`src/data/news.json: ${m}`); };
  if (!src || !Array.isArray(src.items)) fail('no "items" list');
  if (src.items.length > MAX_ITEMS) fail(`${src.items.length} items, at most ${MAX_ITEMS}: remove old ones`);
  const seen = new Set();
  const plain = (s, what, max) => {
    if (typeof s !== 'string' || !s.trim()) fail(`${what} is empty`);
    if (s.length > max) fail(`${what} is ${s.length} characters, at most ${max}`);
    // plain text: no markup, no control characters (the apps show the text as it is)
    if (/[<>\u0000-\u001f\u007f]/.test(s)) fail(`${what} has markup or a control character`);
    return s.trim();
  };
  const items = src.items.map((it, i) => {
    const at = `item ${i + 1}`;
    if (typeof it.id !== 'string' || !/^[a-z0-9][a-z0-9.-]{0,63}$/.test(it.id)) fail(`${at}: id "${it.id}" is not [a-z0-9.-]`);
    if (seen.has(it.id)) fail(`${at}: id "${it.id}" is used twice`);
    seen.add(it.id);
    if (typeof it.date !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(it.date) || isNaN(Date.parse(it.date))) fail(`${at}: date "${it.date}" is not YYYY-MM-DD`);
    let u;
    try { u = new URL(it.url); } catch { fail(`${at}: url is not an address`); }
    if (u.protocol !== 'https:') fail(`${at}: url is not https`);
    if (!NEWS_HOSTS.includes(u.hostname)) fail(`${at}: url host ${u.hostname} is not one of ${NEWS_HOSTS.join(', ')}`);
    const out = { id: it.id, date: it.date, title: plain(it.title, `${at} title`, 80), summary: plain(it.summary, `${at} summary`, 280), url: u.href };
    if (it.min_app_version !== undefined) {
      if (!/^\d+\.\d+\.\d+$/.test(it.min_app_version)) fail(`${at}: min_app_version "${it.min_app_version}" is not X.Y.Z`);
      out.min_app_version = it.min_app_version;
    }
    return out;
  });
  for (let i = 1; i < items.length; i++) if (items[i].date > items[i - 1].date) fail(`item ${i + 1} is newer than item ${i}: newest first`);
  const updated = items.length ? items[0].date : '1970-01-01';
  return JSON.stringify({ version: 1, updated, items }, null, 1) + '\n';
}
