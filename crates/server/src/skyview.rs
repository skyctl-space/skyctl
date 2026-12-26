//! The skyview component (wasm, JS glue, `sky-view.js`, the font, the licence texts) served read-only at `/sky/skyview/<version>/<file>`
//! (milestone I5, ADR 0043's pattern for what the package carries). The package puts the files in `/opt/skyctl/sky/skyview/<version>/`
//! (`scripts/build-deb.sh` stages them from `vendor/skyview-manifest.json`, every one verified by sha256); this route is the only way
//! to them and serves nothing else under `/sky/`: a version or a file that is not a plain name, a path that goes up, a symbolic link, a folder
//! and every other `/sky/...` path answer `404` with the same headers as any answer (`nosniff`, the policy).
//!
//! The version is in the path, so a file never changes under its address and may be kept for a year (`immutable`); a new package has a new
//! version in the path and nothing stale is served. The wasm is `application/wasm` (a browser refuses to compile it otherwise).

use std::path::PathBuf;

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::api::AppState;

/// Where the package's sky data is: `/opt/skyctl/sky` (the `.deb`), and on Windows `sky\` beside the program (the installer's).
pub(crate) fn packaged_dir() -> PathBuf {
    #[cfg(windows)]
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("sky"))) {
        return d;
    }
    // macOS: in the app bundle's `Contents/Resources/sky`, else beside the program
    #[cfg(target_os = "macos")]
    if let Some(d) = crate::platform::shipped("sky") {
        return d;
    }
    PathBuf::from("/opt/skyctl/sky")
}

/// The folders a version's folder is looked for in: `SKYCTL_SKYVIEW_DIR` (a local build, tests), the package's folder, then `sky/skyview` in the state folder.
pub fn default_dirs(state_dir: &std::path::Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = std::env::var_os("SKYCTL_SKYVIEW_DIR").filter(|d| !d.is_empty()) {
        v.push(PathBuf::from(d));
    }
    v.push(packaged_dir().join("skyview"));
    v.push(state_dir.join("sky").join("skyview"));
    v
}

/// The folders a colour tile version's folder is looked for in: `SKYCTL_SKY_COLOUR_DIR` (a local build, tests), the package's folder, then `sky/colour` in the state folder.
pub fn colour_dirs(state_dir: &std::path::Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = std::env::var_os("SKYCTL_SKY_COLOUR_DIR").filter(|d| !d.is_empty()) {
        v.push(PathBuf::from(d));
    }
    v.push(packaged_dir().join("colour"));
    v.push(state_dir.join("sky").join("colour"));
    v
}

/// The folders a deep star pack's version folder is looked for in: `SKYCTL_SKY_DEEP_DIR` (a local build, tests), the package's folder, then `sky/deep` in the state folder.
pub fn deep_dirs(state_dir: &std::path::Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = std::env::var_os("SKYCTL_SKY_DEEP_DIR").filter(|d| !d.is_empty()) {
        v.push(PathBuf::from(d));
    }
    v.push(packaged_dir().join("deep"));
    v.push(state_dir.join("sky").join("deep"));
    v
}

/// The colour pack the box has, as `GET /api/sky/setup` reports it: `{state: "ready", version}` when a version folder in `dirs` holds a `manifest.json` (the package
/// `skyctl-sky-colour` installs one, ADR 0089), else `{state: "missing"}`. The folder's name is the PICTURE's version, not the map component's: the two are
/// released apart. With several, the highest version wins. Nothing here is an error: a box without the package draws the data pack's own all-sky picture.
pub async fn colour_state(dirs: &[PathBuf]) -> serde_json::Value {
    let mut best: Option<String> = None;
    for dir in dirs {
        let Ok(mut rd) = tokio::fs::read_dir(dir).await else { continue };
        while let Ok(Some(e)) = rd.next_entry().await {
            let Some(name) = e.file_name().to_str().map(str::to_owned) else { continue };
            if !plain(&name) || !tokio::fs::symlink_metadata(e.path().join("manifest.json")).await.map(|m| m.is_file()).unwrap_or(false) {
                continue;
            }
            if best.as_deref().is_none_or(|b| natural_cmp(&name, b).is_gt()) {
                best = Some(name);
            }
        }
    }
    match best {
        Some(v) => serde_json::json!({ "state": "ready", "version": v }),
        None => serde_json::json!({ "state": "missing" }),
    }
}

/// The deep star pack's versions the box has, as `GET /api/sky/setup` reports them: `{state: "ready", versions: [..]}` or `{state: "missing"}`. The map asks
/// for a version's files only when it is named here, so a box without the pack is not asked and answers no `404`.
pub async fn deep_state(dirs: &[PathBuf]) -> serde_json::Value {
    let mut versions: Vec<String> = Vec::new();
    for dir in dirs {
        let Ok(mut rd) = tokio::fs::read_dir(dir).await else { continue };
        while let Ok(Some(e)) = rd.next_entry().await {
            let Some(name) = e.file_name().to_str().map(str::to_owned) else { continue };
            if plain(&name) && !versions.contains(&name) && tokio::fs::symlink_metadata(e.path().join("manifest.json")).await.map(|m| m.is_file()).unwrap_or(false) {
                versions.push(name);
            }
        }
    }
    versions.sort_by(|a, b| natural_cmp(a, b));
    if versions.is_empty() { serde_json::json!({ "state": "missing" }) } else { serde_json::json!({ "state": "ready", "versions": versions }) }
}

/// Orders `0.1.0-beta.5` and `0.1.0-beta.10` the way a person would: runs of digits by their number, anything else by its characters.
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn parts(s: &str) -> Vec<(bool, String)> {
        let mut v: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match v.last_mut() {
                Some((k, t)) if *k == d => t.push(c),
                _ => v.push((d, c.to_string())),
            }
        }
        v
    }
    let (pa, pb) = (parts(a), parts(b));
    for (x, y) in pa.iter().zip(pb.iter()) {
        let o = if x.0 && y.0 {
            let (nx, ny) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
            nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny))
        } else {
            x.1.cmp(&y.1)
        };
        if o.is_ne() {
            return o;
        }
    }
    pa.len().cmp(&pb.len())
}

/// `n` is `<prefix><digits>` with at most `max` digits (no sign, no leading zero unless it is `0`).
fn numbered(n: &str, prefix: &str, max: usize) -> bool {
    n.strip_prefix(prefix).is_some_and(|d| !d.is_empty() && d.len() <= max && d.bytes().all(|b| b.is_ascii_digit()) && (d == "0" || !d.starts_with('0')))
}

/// What the colour folder holds that a person's browser may ask for: the tiles `Norder<n>/Dir<n>/Npix<n>.webp` (HiPS layout), the folder's `manifest.json`
/// and `properties`, and its data licence. Anything else is `404` (the unpacked archive is checked as a whole by sha256 when the package is built).
pub(crate) fn colour_path(parts: &[&str]) -> Option<(String, &'static str)> {
    match parts {
        ["manifest.json"] => Some(("manifest.json".into(), "application/json")),
        ["properties"] => Some(("properties".into(), "text/plain; charset=utf-8")),
        ["LICENSE-DATA-sky-DSS2-colour.txt"] => Some(("LICENSE-DATA-sky-DSS2-colour.txt".into(), "text/plain; charset=utf-8")),
        [o, d, f] if numbered(o, "Norder", 2) && numbered(d, "Dir", 8) && f.strip_suffix(".webp").is_some_and(|n| numbered(n, "Npix", 9)) => Some((format!("{o}/{d}/{f}"), "image/webp")),
        _ => None,
    }
}

async fn serve_colour(st: &AppState, parts: &[&str]) -> Response {
    let Some((version, rest)) = parts.split_first() else { return not_found() };
    if !plain(version) {
        return not_found();
    }
    let Some((rel, ctype)) = colour_path(rest) else { return not_found() };
    for dir in &st.opts.colour_dirs {
        let path = dir.join(version).join(&rel);
        if !tokio::fs::symlink_metadata(&path).await.map(|m| m.is_file()).unwrap_or(false) {
            continue;
        }
        let Ok(bytes) = tokio::fs::read(&path).await else { continue };
        let mut res = bytes.into_response();
        let h = res.headers_mut();
        h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ctype));
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
        return res;
    }
    not_found()
}

/// `/sky/deep/<version>/<file>` (or `.../licenses/<file>`): the deep star pack, served read-only to the map. Only the folder's `manifest.json` and a file that manifest
/// lists are answered; anything else is `404`. The version (the skyview release) is in the path, so the answer may be kept for a year.
async fn serve_deep(st: &AppState, parts: &[&str]) -> Response {
    let (version, rel) = match parts {
        [v, f] if plain(v) && plain(f) => (*v, f.to_string()),
        [v, d, f] if plain(v) && *d == "licenses" && plain(f) => (*v, format!("licenses/{f}")),
        _ => return not_found(),
    };
    for dir in &st.opts.deep_dirs {
        let root = dir.join(version);
        let Ok(manifest) = tokio::fs::read(root.join("manifest.json")).await else { continue };
        let listed = rel == "manifest.json"
            || serde_json::from_slice::<serde_json::Value>(&manifest).ok().is_some_and(|m| m["files"].as_array().is_some_and(|fs| fs.iter().any(|f| f["path"].as_str() == Some(rel.as_str()))));
        if !listed {
            continue;
        }
        let path = root.join(&rel);
        if !tokio::fs::symlink_metadata(&path).await.map(|md| md.is_file()).unwrap_or(false) {
            continue;
        }
        let Ok(bytes) = tokio::fs::read(&path).await else { continue };
        let mut res = bytes.into_response();
        let h = res.headers_mut();
        h.insert(header::CONTENT_TYPE, HeaderValue::from_static(if rel.ends_with(".json") { "application/json" } else if rel.starts_with("licenses/") { "text/plain; charset=utf-8" } else { "application/octet-stream" }));
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
        return res;
    }
    not_found()
}

/// A name the route accepts: letters, digits and `. _ + -`, no leading dot (so never `.` or `..`), at most 100 characters.
fn plain(name: &str) -> bool {
    !name.is_empty() && name.len() <= 100 && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
}

fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next().filter(|_| name.contains('.')).unwrap_or("") {
        "wasm" => "application/wasm",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "ttf" => "font/ttf",
        "webp" => "image/webp",
        // `sky-view.d.ts`, the licence texts (LICENSE has no extension) and the notices are text
        _ => "text/plain; charset=utf-8",
    }
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "not found").into_response()
}

/// `GET /sky/*rest`: `skyview/<version>/<file>` is a file of the package, anything else is `404` (the page is not a fallback here).
pub async fn serve(State(st): State<AppState>, asked: axum::http::HeaderMap, Path(rest): Path<String>) -> Response {
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.first() == Some(&"pack") {
        return serve_pack(&st, &parts[1..]).await;
    }
    if parts.first() == Some(&"colour") {
        return serve_colour(&st, &parts[1..]).await;
    }
    if parts.first() == Some(&"deep") {
        return serve_deep(&st, &parts[1..]).await;
    }
    let [kind, version, file] = parts.as_slice() else { return not_found() };
    if *kind != "skyview" || !plain(version) || !plain(file) {
        return not_found();
    }
    for dir in &st.opts.skyview_dirs {
        let path = dir.join(version).join(file);
        // a symbolic link or a folder is not a file of the package
        if !tokio::fs::symlink_metadata(&path).await.map(|m| m.is_file()).unwrap_or(false) {
            continue;
        }
        let (bytes, encoding) = match precompressed(&path, &asked).await {
            Some((bytes, encoding)) => (bytes, Some(encoding)),
            None => match tokio::fs::read(&path).await {
                Ok(bytes) => (bytes, None),
                Err(_) => continue,
            },
        };
        let mut res = bytes.into_response();
        let h = res.headers_mut();
        h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime(file)));
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
        h.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
        if let Some(e) = encoding {
            h.insert(header::CONTENT_ENCODING, HeaderValue::from_static(e));
        }
        return res;
    }
    not_found()
}

/// The `.br` or `.gz` the package carries beside a file of the component, when the browser takes that encoding (`br` first, the smaller).
async fn precompressed(path: &std::path::Path, asked: &axum::http::HeaderMap) -> Option<(Vec<u8>, &'static str)> {
    let accepts = asked.get_all(header::ACCEPT_ENCODING).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(','));
    // "q=0" is a refusal
    let taken: Vec<&str> = accepts.filter(|a| !a.split(';').skip(1).any(|p| matches!(p.trim(), "q=0" | "q=0.0"))).map(|a| a.split(';').next().unwrap_or("").trim()).collect();
    for (encoding, suffix) in [("br", "br"), ("gzip", "gz")] {
        if !taken.contains(&encoding) {
            continue;
        }
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(suffix);
        let side = PathBuf::from(name);
        if tokio::fs::symlink_metadata(&side).await.map(|m| m.is_file()).unwrap_or(false) {
            if let Ok(bytes) = tokio::fs::read(&side).await {
                return Some((bytes, encoding));
            }
        }
    }
    None
}

/// `/sky/pack/<pack_version>/<file>` (or `.../licenses/<file>`): the data pack the box reads for its own sky routes, served read-only to the map so the page
/// loads the same files the server does. Only a file that the pack's own `manifest.json` lists is served (and the manifest itself), and only under the
/// version that manifest names: any other version, file or shape is `404`. The version is in the path, so the answer may be kept for a year.
async fn serve_pack(st: &AppState, parts: &[&str]) -> Response {
    let (version, rel) = match parts {
        [v, f] if plain(v) && plain(f) => (*v, f.to_string()),
        [v, d, f] if plain(v) && *d == "licenses" && plain(f) => (*v, format!("licenses/{f}")),
        _ => return not_found(),
    };
    let Some(dir) = st.opts.sky.pack_dir() else { return not_found() };
    let Ok(manifest) = tokio::fs::read(dir.join("manifest.json")).await else { return not_found() };
    let Ok(m) = serde_json::from_slice::<serde_json::Value>(&manifest) else { return not_found() };
    if m["pack_version"].as_str() != Some(version) {
        return not_found();
    }
    let listed = rel == "manifest.json" || m["files"].as_array().is_some_and(|fs| fs.iter().any(|f| f["path"].as_str() == Some(rel.as_str())));
    if !listed {
        return not_found();
    }
    let path = dir.join(&rel);
    if !tokio::fs::symlink_metadata(&path).await.map(|md| md.is_file()).unwrap_or(false) {
        return not_found();
    }
    let Ok(bytes) = tokio::fs::read(&path).await else { return not_found() };
    let mut res = bytes.into_response();
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(if rel.ends_with(".json") { "application/json" } else if rel.ends_with(".webp") { "image/webp" } else if rel.starts_with("licenses/") { "text/plain; charset=utf-8" } else { "application/octet-stream" }));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_names_only() {
        for ok in ["0.1.0", "skyview_wasm_bg.wasm", "sky-view.d.ts", "LICENSE", "1.0.0+dev1"] {
            assert!(plain(ok), "{ok}");
        }
        for bad in ["", ".", "..", ".hidden", "a/b", "a\\b", "a%2fb", "a b", "é", &"x".repeat(101)] {
            assert!(!plain(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_types_a_browser_needs() {
        assert_eq!(mime("skyview_wasm_bg.wasm"), "application/wasm");
        assert_eq!(mime("sky-view.js"), "text/javascript; charset=utf-8");
        assert_eq!(mime("skyview_wasm.js"), "text/javascript; charset=utf-8");
        assert_eq!(mime("DejaVuSansMono.ttf"), "font/ttf");
        assert_eq!(mime("moon.webp"), "image/webp");
        assert_eq!(mime("LICENSE"), "text/plain; charset=utf-8");
        assert_eq!(mime("sky-view.d.ts"), "text/plain; charset=utf-8");
    }
}

#[cfg(test)]
mod route_tests {
    use super::*;
    use crate::api::{router, AppState, Options};
    use axum::body::Body;
    use axum::http::Request;
    use std::sync::Arc;
    use tower::ServiceExt;

    struct Rig {
        app: axum::Router,
        dir: PathBuf,
    }

    /// A router with a package folder holding `0.1.0/{skyview_wasm_bg.wasm, sky-view.js, LICENSE}`, a link and a folder next to them, and a page to fall back to.
    async fn rig(tag: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("skyctl-skyview-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pkg = dir.join("pkg");
        std::fs::create_dir_all(pkg.join("0.1.0").join("sub")).unwrap();
        std::fs::write(pkg.join("0.1.0").join("skyview_wasm_bg.wasm"), b"\0asm\x01\0\0\0").unwrap();
        std::fs::write(pkg.join("0.1.0").join("sky-view.js"), b"export const x = 1\n").unwrap();
        std::fs::write(pkg.join("0.1.0").join("LICENSE"), b"MIT\n").unwrap();
        std::fs::write(dir.join("secret.txt"), b"not for the web").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("secret.txt"), pkg.join("0.1.0").join("link.txt")).unwrap();
        std::fs::create_dir_all(dir.join("web")).unwrap();
        std::fs::write(dir.join("web").join("index.html"), b"<html>the page</html>").unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let opts = Options { skyview_dirs: vec![dir.join("missing"), pkg], ..Default::default() };
        let app = router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.join("web"));
        Rig { app, dir }
    }

    async fn get(app: &axum::Router, path: &str) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
        let res = app.clone().oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap();
        let (p, b) = res.into_parts();
        (p.status, p.headers, axum::body::to_bytes(b, usize::MAX).await.unwrap().to_vec())
    }

    /// The page and the component are sent as the package compressed them (`web/scripts/precompress.mjs`): same type, same CSP, `Content-Encoding` said.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn precompressed_files_are_sent_to_a_browser_that_takes_them_with_the_same_headers() {
        let r = rig("compressed").await;
        let (web, pkg) = (r.dir.join("web"), r.dir.join("pkg").join("0.1.0"));
        std::fs::create_dir_all(web.join("assets")).unwrap();
        for (path, plain) in [(web.join("assets/index-abc.js"), "plain js"), (web.join("index.html"), "<html>the page</html>"), (pkg.join("skyview_wasm_bg.wasm"), "plain wasm")] {
            std::fs::write(&path, plain).unwrap();
            for suffix in ["br", "gz"] {
                std::fs::write(format!("{}.{suffix}", path.display()), format!("{suffix} of {plain}")).unwrap();
            }
        }
        let ask = |path: &'static str, accept: Option<&'static str>| {
            let app = r.app.clone();
            async move {
                let mut q = Request::get(path);
                if let Some(a) = accept {
                    q = q.header(header::ACCEPT_ENCODING, a);
                }
                let (p, b) = app.oneshot(q.body(Body::empty()).unwrap()).await.unwrap().into_parts();
                (p.headers, String::from_utf8(axum::body::to_bytes(b, usize::MAX).await.unwrap().to_vec()).unwrap())
            }
        };
        for (path, kind, plain) in [("/assets/index-abc.js", "javascript", "plain js"), ("/", "text/html", "<html>the page</html>"), ("/sky/skyview/0.1.0/skyview_wasm_bg.wasm", "application/wasm", "plain wasm")] {
            for (accept, encoding, body) in [(Some("gzip, deflate, br"), Some("br"), format!("br of {plain}")), (Some("gzip"), Some("gzip"), format!("gz of {plain}")), (Some("br;q=0, identity"), None, plain.to_string()), (None, None, plain.to_string())] {
                let (h, b) = ask(path, accept).await;
                assert_eq!((h.get(header::CONTENT_ENCODING).map(|v| v.to_str().unwrap()), b), (encoding, body), "{path} {accept:?}");
                assert!(h[header::CONTENT_TYPE].to_str().unwrap().contains(kind), "{path}: {:?}", h[header::CONTENT_TYPE]);
                assert!(h[header::CONTENT_SECURITY_POLICY].to_str().unwrap().contains("script-src 'self'"), "{path}");
                assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
            }
        }
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_file_of_the_package_is_served_with_its_type_a_long_cache_and_nosniff() {
        let r = rig("ok").await;
        let (s, h, b) = get(&r.app, "/sky/skyview/0.1.0/skyview_wasm_bg.wasm").await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(h[header::CONTENT_TYPE], "application/wasm");
        assert_eq!(h[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
        assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert!(h[header::CONTENT_SECURITY_POLICY].to_str().unwrap().contains("script-src 'self' 'wasm-unsafe-eval'"));
        assert_eq!(b, b"\0asm\x01\0\0\0");
        let (s, h, _) = get(&r.app, "/sky/skyview/0.1.0/sky-view.js").await;
        assert_eq!((s, h[header::CONTENT_TYPE].to_str().unwrap()), (StatusCode::OK, "text/javascript; charset=utf-8"));
        let (s, h, _) = get(&r.app, "/sky/skyview/0.1.0/LICENSE").await;
        assert_eq!((s, h[header::CONTENT_TYPE].to_str().unwrap()), (StatusCode::OK, "text/plain; charset=utf-8"));
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn nothing_else_under_sky_is_served_and_the_page_is_never_the_answer() {
        let r = rig("404").await;
        for path in [
            "/sky/skyview/0.1.0/nope.wasm",     // not in the package
            "/sky/skyview/0.9.9/sky-view.js",   // another version
            "/sky/skyview/0.1.0/sub",           // a folder
            "/sky/skyview/0.1.0/link.txt",      // a symbolic link
            "/sky/skyview/0.1.0/../secret.txt",
            "/sky/skyview/0.1.0/%2e%2e/secret.txt",
            "/sky/skyview/0.1.0/..%2fsecret.txt",
            "/sky/skyview/0.1.0/.hidden",
            "/sky/skyview/../secret.txt",
            "/sky/skyview/0.1.0",
            "/sky/skyview/",
            "/sky/skyview",
            "/sky/pack/2026.12.1/manifest.json",
            "/sky/anything",
            "/sky/skyview/0.1.0/sub/x",
        ] {
            let (s, h, b) = get(&r.app, path).await;
            assert_eq!(s, StatusCode::NOT_FOUND, "{path}");
            assert!(!String::from_utf8_lossy(&b).contains("the page") && !String::from_utf8_lossy(&b).contains("not for the web"), "{path}");
            assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff", "{path}");
        }
        // only GET: the files are read-only
        let res = r.app.clone().oneshot(Request::put("/sky/skyview/0.1.0/sky-view.js").body(Body::from("x")).unwrap()).await.unwrap();
        assert!(res.status() == StatusCode::METHOD_NOT_ALLOWED || res.status() == StatusCode::NOT_FOUND, "{}", res.status());
        let _ = std::fs::remove_dir_all(&r.dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_pack_is_served_to_the_map_only_as_its_manifest_lists_it() {
        let dir = std::env::temp_dir().join(format!("skyctl-skypack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pack = dir.join("pack");
        std::fs::create_dir_all(pack.join("licenses")).unwrap();
        std::fs::write(pack.join("manifest.json"), br#"{"pack_version":"2026.12.1","files":[{"path":"stars-L0.svs"},{"path":"licenses/L.txt"}]}"#).unwrap();
        std::fs::write(pack.join("stars-L0.svs"), b"SVS").unwrap();
        std::fs::write(pack.join("licenses").join("L.txt"), b"licence").unwrap();
        std::fs::write(pack.join("unlisted.bin"), b"no").unwrap();
        std::fs::create_dir_all(dir.join("web")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let opts = Options { sky: Arc::new(crate::skyapi::Sky::new(vec![pack])), ..Default::default() };
        let app = router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.join("web"));
        let (s, h, b) = get(&app, "/sky/pack/2026.12.1/stars-L0.svs").await;
        assert_eq!((s, b), (StatusCode::OK, b"SVS".to_vec()));
        assert_eq!(h[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
        assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(get(&app, "/sky/pack/2026.12.1/manifest.json").await.1[header::CONTENT_TYPE], "application/json");
        assert_eq!(get(&app, "/sky/pack/2026.12.1/licenses/L.txt").await.0, StatusCode::OK);
        for path in ["/sky/pack/2026.12.1/unlisted.bin", "/sky/pack/2099.1.1/stars-L0.svs", "/sky/pack/2026.12.1/../manifest.json", "/sky/pack/2026.12.1/licenses/../stars-L0.svs", "/sky/pack/2026.12.1/a/b/c", "/sky/pack/2026.12.1", "/sky/pack/", "/sky/pack/2026.12.1/nope.svs"] {
            assert_eq!(get(&app, path).await.0, StatusCode::NOT_FOUND, "{path}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_colour_pack_is_missing_until_a_version_folder_with_a_manifest_exists_and_the_highest_version_wins() {
        let dir = std::env::temp_dir().join(format!("skyctl-colour-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (empty, state) = (dir.join("empty"), dir.join("state"));
        std::fs::create_dir_all(&empty).unwrap();
        // no folder at all, an empty one, a version folder without a manifest (a half-installed pack): the same calm answer
        assert_eq!(colour_state(&[dir.join("nowhere")]).await, serde_json::json!({ "state": "missing" }));
        assert_eq!(colour_state(std::slice::from_ref(&empty)).await, serde_json::json!({ "state": "missing" }));
        std::fs::create_dir_all(state.join("0.1.0-beta.5")).unwrap();
        assert_eq!(colour_state(std::slice::from_ref(&state)).await["state"], "missing");
        for v in ["0.1.0-beta.5", "0.1.0-beta.10", "0.1.0-beta.9"] {
            std::fs::create_dir_all(state.join(v)).unwrap();
            std::fs::write(state.join(v).join("manifest.json"), b"{}").unwrap();
        }
        assert_eq!(colour_state(&[empty, state]).await, serde_json::json!({ "state": "ready", "version": "0.1.0-beta.10" }));
        assert!(natural_cmp("0.2.0", "0.10.0").is_lt() && natural_cmp("1.0", "1.0.1").is_lt() && natural_cmp("0.1.0-beta.5", "0.1.0-beta.5").is_eq());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn colour_tiles_are_served_by_their_layout_only() {
        let dir = std::env::temp_dir().join(format!("skyctl-colour-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let col = dir.join("col").join("0.1.0");
        std::fs::create_dir_all(col.join("Norder3").join("Dir0")).unwrap();
        std::fs::write(col.join("Norder3").join("Dir0").join("Npix7.webp"), b"RIFFwebp").unwrap();
        std::fs::write(col.join("manifest.json"), b"{}").unwrap();
        std::fs::write(col.join("Norder3").join("Dir0").join("notes.txt"), b"no").unwrap();
        std::fs::write(col.join(".pinned"), b"hash").unwrap();
        std::fs::write(dir.join("secret.txt"), b"not for the web").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("secret.txt"), col.join("Norder3").join("Dir0").join("Npix8.webp")).unwrap();
        std::fs::create_dir_all(dir.join("web")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let opts = Options { colour_dirs: vec![dir.join("missing"), dir.join("col")], ..Default::default() };
        let app = router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.join("web"));
        let (s, h, b) = get(&app, "/sky/colour/0.1.0/Norder3/Dir0/Npix7.webp").await;
        assert_eq!((s, h[header::CONTENT_TYPE].to_str().unwrap(), b), (StatusCode::OK, "image/webp", b"RIFFwebp".to_vec()));
        assert_eq!(h[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
        assert_eq!(get(&app, "/sky/colour/0.1.0/manifest.json").await.1[header::CONTENT_TYPE], "application/json");
        for path in ["/sky/colour/0.1.0/Norder3/Dir0/Npix9.webp", "/sky/colour/0.9.9/Norder3/Dir0/Npix7.webp", "/sky/colour/0.1.0/Norder3/Dir0/notes.txt", "/sky/colour/0.1.0/.pinned",
            "/sky/colour/0.1.0/Norder3/Dir0/Npix8.webp", "/sky/colour/0.1.0/Norder03/Dir0/Npix7.webp", "/sky/colour/0.1.0/Norder3/Dir0/../../../secret.txt", "/sky/colour/0.1.0/Norder3/Dir0", "/sky/colour/0.1.0", "/sky/colour/", "/sky/colour"] {
            assert_eq!(get(&app, path).await.0, StatusCode::NOT_FOUND, "{path}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_deep_pack_serves_what_its_manifest_lists_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("skyctl-deep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let deep = dir.join("deep").join("0.1.0");
        std::fs::create_dir_all(deep.join("licenses")).unwrap();
        std::fs::write(deep.join("manifest.json"), br#"{"files":[{"path":"stars-L2.svs"},{"path":"licenses/LICENSE-DATA-stars-ESA.txt"}]}"#).unwrap();
        std::fs::write(deep.join("stars-L2.svs"), b"SVST").unwrap();
        std::fs::write(deep.join("licenses").join("LICENSE-DATA-stars-ESA.txt"), b"ESA").unwrap();
        std::fs::write(deep.join("stars-L9.svs"), b"not listed").unwrap();
        std::fs::write(deep.join(".pinned"), b"hash").unwrap();
        std::fs::write(dir.join("secret.txt"), b"not for the web").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("secret.txt"), deep.join("stars-L2x.svs")).unwrap();
        std::fs::create_dir_all(dir.join("web")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let opts = Options { deep_dirs: vec![dir.join("missing"), dir.join("deep")], ..Default::default() };
        let app = router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.join("web"));
        let (s, h, b) = get(&app, "/sky/deep/0.1.0/stars-L2.svs").await;
        assert_eq!((s, h[header::CONTENT_TYPE].to_str().unwrap(), b), (StatusCode::OK, "application/octet-stream", b"SVST".to_vec()));
        assert_eq!(h[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
        assert_eq!(get(&app, "/sky/deep/0.1.0/manifest.json").await.1[header::CONTENT_TYPE], "application/json");
        assert_eq!(get(&app, "/sky/deep/0.1.0/licenses/LICENSE-DATA-stars-ESA.txt").await.1[header::CONTENT_TYPE], "text/plain; charset=utf-8");
        for path in ["/sky/deep/0.1.0/stars-L9.svs", "/sky/deep/0.1.0/stars-L2x.svs", "/sky/deep/0.9.9/stars-L2.svs", "/sky/deep/0.1.0/.pinned", "/sky/deep/0.1.0/../secret.txt",
            "/sky/deep/0.1.0/licenses", "/sky/deep/0.1.0", "/sky/deep/", "/sky/deep"] {
            assert_eq!(get(&app, path).await.0, StatusCode::NOT_FOUND, "{path}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_box_with_no_package_folder_answers_404_for_every_file() {
        let dir = std::env::temp_dir().join(format!("skyctl-skyview-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("web")).unwrap();
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.join("web"));
        assert_eq!(get(&app, "/sky/skyview/0.1.0/sky-view.js").await.0, StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
