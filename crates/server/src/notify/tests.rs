use super::*;
use axum::body::Body;
use tower::ServiceExt;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-notify-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn on(n: &Notify) {
    n.update(&json!({ "enabled": true })).unwrap();
}

fn cond(key: &str, after_s: f64) -> Cond {
    Cond { key: key.into(), text_key: "alert.run_waiting", params: vec![], after_s }
}

#[test]
fn a_server_is_https_or_a_machine_of_the_persons_own_network() {
    for ok in ["https://ntfy.sh", "https://ntfy.example.org:8443/", "http://127.0.0.1:8081", "http://ntfy.local", "http://192.168.1.20", "http://nas"] {
        assert!(validate_server(ok).is_some(), "{ok}");
    }
    for bad in ["http://ntfy.sh", "ntfy.sh", "https://", "https://a/b", "https://u:p@host", "https://host?x=1", "ftp://host", "https://ho st", "https://host:0", "https://host:99999", "http://8.8.8.8", "https://-bad.example"] {
        assert!(validate_server(bad).is_none(), "{bad}");
    }
    assert_eq!(validate_server("https://ntfy.sh/").as_deref(), Some("https://ntfy.sh"));
}

#[test]
fn a_new_box_has_a_random_topic_kept_in_a_private_file_and_alerts_are_off() {
    let d = dir("topic");
    let n = Notify::open_with(&d, Arc::new(Sim::default()));
    let c = n.config();
    assert!(!c.enabled && c.server == DEFAULT_SERVER && c.topic.starts_with("skyctl-") && c.topic.len() == 7 + 32, "{c:?}");
    let again = Notify::open_with(&d, Arc::new(Sim::default()));
    assert_eq!(again.config().topic, c.topic, "the topic the person subscribed to is the one that is kept");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(d.join("notify.json")).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert_ne!(Notify::default().config().topic, c.topic);
}

#[test]
fn one_alert_at_once_one_repeat_after_ten_minutes_and_nothing_later() {
    let n = Notify::default();
    on(&n);
    let c = [cond("run_wait:r1", 0.0)];
    assert_eq!(n.observe(1000.0, &c).len(), 1, "at once");
    assert!(n.observe(1000.0 + 599.0, &c).is_empty());
    let d = n.observe(1000.0 + 600.0, &c);
    assert_eq!(d.len(), 1);
    assert!(d[0].repeat);
    for t in [1700.0, 2600.0, 5000.0, 90_000.0] {
        assert!(n.observe(t, &c).is_empty(), "nothing after the repeat ({t})");
    }
}

#[test]
fn a_read_alert_is_not_repeated_and_an_ended_one_sends_nothing() {
    let n = Notify::default();
    on(&n);
    let c = [cond("a", 0.0), cond("b", 0.0)];
    assert_eq!(n.observe(0.0, &c).len(), 2);
    assert_eq!(n.mark_read(), 2);
    assert!(n.observe(700.0, &c).is_empty(), "read: no repeat");
    // an incident that ended and comes back is a new one
    assert!(n.observe(800.0, &[]).is_empty());
    assert_eq!(n.observe(900.0, &[cond("a", 0.0)]).len(), 1);
    // one that ends before its repeat sends no repeat
    assert!(n.observe(1000.0, &[]).is_empty());
    assert!(n.observe(1600.0, &[]).is_empty());
}

#[test]
fn a_condition_must_last_before_it_is_an_alert() {
    let n = Notify::default();
    on(&n);
    let c = [cond("mount_lost:r", 60.0)];
    assert!(n.observe(0.0, &c).is_empty());
    assert!(n.observe(59.0, &c).is_empty());
    assert_eq!(n.observe(61.0, &c).len(), 1);
    // it came back before the minute: nothing was said
    let m = Notify::default();
    on(&m);
    assert!(m.observe(0.0, &c).is_empty());
    assert!(m.observe(30.0, &[]).is_empty());
    assert!(m.observe(70.0, &c).is_empty());
}

#[test]
fn nothing_is_sent_while_alerts_are_off_and_an_incident_made_then_stays_silent() {
    let n = Notify::default();
    let c = [cond("a", 0.0)];
    assert!(n.observe(0.0, &c).is_empty());
    on(&n);
    assert!(n.observe(5.0, &c).is_empty(), "made while off");
    assert!(n.observe(700.0, &c).is_empty());
}

#[test]
fn an_event_that_says_why_the_box_did_not_go_back_refines_the_text() {
    let n = Notify::default();
    on(&n);
    n.observe(0.0, &[]);
    n.observe(1.0, &[cond("run_wait:r1", 100.0)]);
    refine_from(&n, &json!({ "event": "run_preauth_refused", "detail": { "run": "r1", "why": "too_low" } }));
    let d = n.observe(200.0, &[cond("run_wait:r1", 100.0)]);
    assert_eq!(d[0].text_key, "alert.refused.too_low");
}

#[test]
fn the_text_is_keyed_short_and_holds_only_the_boxs_name() {
    let n = Notify::default();
    let d = Due { text_key: "alert.run_waiting", params: vec![], repeat: false };
    let a = n.compose(&d, "Back\u{202e}yard\nrig");
    assert_eq!(a.title, "Backyard rig: needs you", "{a:?}");
    assert!(a.message.contains("waiting for you") && a.priority == 4);
    let r = n.compose(&Due { repeat: true, ..d }, &"x".repeat(500));
    assert!(r.title.contains("still needs you") && r.priority == 5 && r.title.chars().count() <= 80, "{r:?}");
    for k in ["alert.flip.search_failed", "alert.mount_lost", "alert.run_failed", "alert.refused.other"] {
        assert_ne!(crate::msg::render(k, &[]), k);
    }
}

#[test]
fn the_secrets_go_to_curl_on_its_input_and_the_body_is_json() {
    let c = Config { enabled: true, server: "https://ntfy.sh".into(), topic: "skyctl-abc".into(), token: Some("tk_secret\"x".into()) };
    let a = Alert { title: "T \"q\"".into(), message: "m".into(), priority: 4, tags: vec!["warning"] };
    let cfg = curl_config(&c, &a);
    assert!(cfg.contains("url = \"https://ntfy.sh\"") && cfg.contains("Authorization: Bearer tk_secret\\\"x") && cfg.contains("data-raw ="), "{cfg}");
    assert!(cfg.contains("skyctl-abc"));
}

/// A fake ntfy server: answers 200 to one POST and keeps what it was sent.
fn fake_ntfy(status: u16) -> (String, std::thread::JoinHandle<String>) {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let h = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = s.read(&mut buf).unwrap_or(0);
            got.extend_from_slice(&buf[..n]);
            let t = String::from_utf8_lossy(&got).to_string();
            if n == 0 || t.split_once("\r\n\r\n").is_some_and(|(h, b)| h.to_ascii_lowercase().split("content-length: ").nth(1).and_then(|v| v.split("\r\n").next()?.parse::<usize>().ok()).is_some_and(|l| b.len() >= l)) {
                break;
            }
        }
        let _ = s.write_all(format!("HTTP/1.1 {status} X\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}").as_bytes());
        String::from_utf8_lossy(&got).to_string()
    });
    (url, h)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_real_sender_posts_json_to_a_local_fake_server_with_the_token_in_a_header() {
    let (url, h) = fake_ntfy(200);
    let n = Arc::new(Notify::build(None, Config::fresh(), Arc::new(Curl)));
    n.update(&json!({ "enabled": true, "server": url, "token": "tk_abc" })).unwrap();
    let a = Alert { title: "Rig: needs you".into(), message: "The run is waiting for you.".into(), priority: 4, tags: vec!["warning"] };
    assert_eq!(n.deliver(a, "alert", Duration::from_millis(10)).await, Ok(()));
    let got = h.join().unwrap();
    let topic = n.config().topic;
    assert!(got.starts_with("POST / ") && got.contains("Bearer tk_abc") && got.contains(&format!("\"topic\":\"{topic}\"")) && got.contains("\"priority\":4"), "{got}");
    assert!(n.view()["last"]["ok"] == json!(true));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_refuses_is_tried_three_times_and_reported_without_the_secret() {
    let n = Arc::new(Notify::build(None, Config::fresh(), Arc::new(Curl)));
    // nothing listens on this port
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    drop(l);
    n.update(&json!({ "enabled": true, "server": url, "token": "tk_hidden" })).unwrap();
    let a = Alert { title: "t".into(), message: "m".into(), priority: 4, tags: vec![] };
    let e = n.deliver(a, "test", Duration::from_millis(5)).await.unwrap_err();
    assert!(e.starts_with("curl_"), "{e}");
    let v = n.view().to_string();
    assert!(!v.contains("tk_hidden") && v.contains("\"ok\":false"), "{v}");
}

fn status_waiting() -> crate::status::Status {
    let mut s = crate::status::Status::default();
    s.run_recovery = Some(crate::runcheck::RunRecovery {
        run_id: "r1".into(),
        phase: "waiting_for_resume",
        cause: "restart".into(),
        gap_s: None,
        headline: String::new(),
        headline_key: String::new(),
        headline_params: Default::default(),
        checks: vec![],
        cause_key: String::new(),
        will_move_keys: vec![],
        will_move: vec![],
        waiting_for: vec![],
        waiting_for_keys: vec![],
        cooler: None,
        grace_until_unix: None,
    });
    s
}

#[test]
fn the_conditions_come_from_the_status() {
    assert!(conditions(&crate::status::Status::default()).is_empty());
    let c = conditions(&status_waiting());
    assert_eq!(c.len(), 1);
    assert_eq!((c[0].key.as_str(), c[0].text_key), ("run_wait:r1", "alert.run_waiting"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_watcher_turn_sends_one_alert_through_the_sim_and_a_failure_is_an_event_not_a_stop() {
    let sim = Arc::new(Sim::default());
    let d = dir("turn");
    let n = Arc::new(Notify::open_with(&d, sim.clone()));
    on(&n);
    let j = crate::journal::Journal::default();
    let s = status_waiting();
    assert_eq!(turn(&n, &s, &[], "Rig", &j, Duration::from_millis(1)).await, 1);
    assert_eq!(turn(&n, &s, &[], "Rig", &j, Duration::from_millis(1)).await, 0, "once per incident");
    let sent = sim.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    let all = format!("{}{}", sent[0].title, sent[0].message);
    assert!(all.contains("Rig") && !all.contains(&n.config().topic), "{all}");
    // a sender that fails
    struct Down;
    impl Sender for Down {
        fn send(&self, _: &Config, _: &Alert) -> Result<(), String> {
            Err("curl_7".into())
        }
    }
    let m = Arc::new(Notify::open_with(&dir("down"), Arc::new(Down)));
    on(&m);
    assert_eq!(turn(&m, &s, &[], "Rig", &j, Duration::from_millis(1)).await, 0);
    let ev = j.since(0, 10).events;
    assert!(ev.iter().any(|e| e["event"] == "notify_failed" && e["detail"]["code"] == "curl_7"), "{ev:?}");
    assert!(!ev.iter().any(|e| e.to_string().contains(&m.config().topic)));
}

async fn call(app: &axum::Router, method: &str, uri: &str, body: Value) -> (StatusCode, Value, String) {
    let r = app.clone().oneshot(axum::http::Request::builder().method(method).uri(uri).header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let st = r.status();
    let b = axum::body::to_bytes(r.into_body(), 1_000_000).await.unwrap();
    (st, serde_json::from_slice(&b).unwrap_or(Value::Null), String::from_utf8_lossy(&b).to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_routes_set_test_and_never_return_the_token() {
    let d = dir("routes");
    let storage = Arc::new(crate::storage::Storage::load(d.join("cfg.json"), d.join("data")));
    let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
    let sim = Arc::new(Sim::default());
    let notify = Arc::new(Notify::open_with(&d.join("state"), sim.clone()));
    let opts = crate::api::Options { notify: notify.clone(), ..Default::default() };
    let access = crate::access_http::Access::temp();
    let app = crate::api::router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), access: access.clone(), opts }, d.clone());
    let (s, v, _) = call(&app, "GET", "/api/notify", Value::Null).await;
    assert_eq!((s, v["enabled"].clone(), v["sim"].clone(), v["repeat_after_minutes"].clone()), (StatusCode::OK, json!(false), json!(true), json!(10)), "{v}");
    let topic = v["topic"].as_str().unwrap().to_string();
    let (s, v, raw) = call(&app, "PUT", "/api/notify", json!({ "enabled": true, "token": "tk_very_secret", "server": "https://ntfy.example.org" })).await;
    assert_eq!((s, v["enabled"].clone(), v["token_set"].clone()), (StatusCode::OK, json!(true), json!(true)), "{raw}");
    assert!(!raw.contains("tk_very_secret"));
    assert_eq!(v["topic"], json!(topic));
    for bad in [json!({ "server": "http://ntfy.sh" }), json!({ "token": "has space" }), json!({ "enabled": "yes" }), json!({ "other": 1 })] {
        let (s, v, raw) = call(&app, "PUT", "/api/notify", bad.clone()).await;
        assert_eq!((s, v["key"].clone()), (StatusCode::BAD_REQUEST, json!("error.notify.invalid")), "{bad}: {raw}");
        assert!(!raw.contains("ntfy.sh"), "a value is never echoed: {raw}");
    }
    let (s, _, _) = call(&app, "POST", "/api/notify/test", Value::Null).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(sim.sent.lock().unwrap().len(), 1);
    let (s, v, _) = call(&app, "POST", "/api/notify/read", Value::Null).await;
    assert_eq!((s, v["read"].clone()), (StatusCode::OK, json!(0)));
    let (_, v, _) = call(&app, "PUT", "/api/notify", json!({ "new_topic": true, "token": null })).await;
    assert!(v["topic"] != json!(topic) && v["token_set"] == json!(false));
    // the audit log says what kind of change, never a value
    let page = access.audit.read(0, 100);
    let log = serde_json::to_string(&skyctl_access::audit::page_json("b", &page)).unwrap();
    assert!(log.contains("security.notify_changed") && log.contains("security.notify_tested"), "{log}");
    assert!(!log.contains("tk_very_secret") && !log.contains(&topic) && !log.contains("ntfy.example.org"), "{log}");
}
