import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path';
export function serve(dir, port = 0) {
  const types = { '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.js': 'text/javascript', '.svg': 'image/svg+xml', '.jpg': 'image/jpeg', '.png': 'image/png', '.webp': 'image/webp', '.avif': 'image/avif', '.woff2': 'font/woff2', '.xml': 'application/xml', '.txt': 'text/plain' };
  const srv = http.createServer((req, res) => {
    let u = decodeURIComponent(req.url.split('?')[0]); if (u.endsWith('/')) u += 'index.html';
    let f = path.join(dir, u);
    if (!f.startsWith(dir) || !fs.existsSync(f)) { const nf = path.join(dir, '404.html'); res.writeHead(404, { 'content-type': types['.html'] }); return res.end(fs.readFileSync(nf)); }
    res.writeHead(200, { 'content-type': types[path.extname(f)] || 'application/octet-stream' }); res.end(fs.readFileSync(f));
  });
  return new Promise((r) => srv.listen(port, '127.0.0.1', () => r({ srv, port: srv.address().port })));
}
