#!/usr/bin/env python3
"""Tests of scripts/skyctl-mcp.py against a mock Pi that serves the committed API description. Run: python3 scripts/test_skyctl_mcp.py"""
import base64, http.server, importlib.util, json, os, subprocess, sys, threading, unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("mcp", os.path.join(HERE, "skyctl-mcp.py"))
mcp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mcp)
OPENAPI = open(os.path.join(HERE, "..", "docs", "reference", "openapi.json")).read()
SEEN = []


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_any(self):
        n = int(self.headers.get("content-length") or 0)
        body = self.rfile.read(n).decode() if n else ""
        SEEN.append((self.command, self.path, body, self.headers.get("authorization")))
        path = self.path.split("?")[0]
        if path == "/api/openapi.json":
            code, text = 200, OPENAPI
        elif path == "/api/status":
            code, text = 200, json.dumps({"version": "9.9.9", "capture": {"state": "idle"}})
        elif path == "/api/mount/goto":
            code, text = 400, json.dumps({"error": "no mount connected"})
        elif path == "/api/debug/events":
            code, text = 200, json.dumps([{"ev": "capture_end"}])
        else:
            code, text = 200, json.dumps({"ok": True, "path": self.path, "body": body})
        data = text.encode()
        self.send_response(code)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    do_GET = do_POST = do_PUT = do_DELETE = do_any


class PiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        cls.httpd.password = None
        threading.Thread(target=cls.httpd.serve_forever, daemon=True).start()
        cls.url = f"http://127.0.0.1:{cls.httpd.server_address[1]}"

    @classmethod
    def tearDownClass(cls):
        cls.httpd.shutdown()

    def server(self, allow=(), password=None, token=None):
        return mcp.Server(mcp.Pi(self.url, password, token=token), allow)

    def rpc(self, s, method, params=None, mid=1):
        return s.handle({"jsonrpc": "2.0", "id": mid, "method": method, "params": params or {}})

    def test_the_handshake_and_the_unknown(self):
        s = self.server()
        r = self.rpc(s, "initialize", {"protocolVersion": "2025-03-26"})
        self.assertEqual(r["result"]["protocolVersion"], "2025-03-26")
        self.assertIn("tools", r["result"]["capabilities"])
        self.assertIsNone(s.handle({"jsonrpc": "2.0", "method": "notifications/initialized"}))
        self.assertEqual(self.rpc(s, "ping")["result"], {})
        self.assertEqual(self.rpc(s, "nonsense")["error"]["code"], -32601)

    def test_by_default_only_what_never_changes_anything_is_offered(self):
        tools = self.rpc(self.server(), "tools/list")["result"]["tools"]
        names = {t["name"] for t in tools}
        self.assertIn("get_api_status", names)
        self.assertIn("get_api_debug_events", names)
        self.assertNotIn("post_api_mount_slew", names, "a move is not offered without --allow moves")
        self.assertNotIn("post_api_files_delete", names)
        self.assertNotIn("put_api_camera_cooler", names)
        self.assertNotIn("post_api_debug_sim_camera_drop", names)
        for t in tools:
            self.assertTrue(t["description"].startswith("[read]") or t["description"].startswith("[debug]"), t["name"])
            self.assertLessEqual(len(t["name"]), 64)
        self.assertEqual(len(names), len(tools), "names are unique")
        # the streams and files are not JSON: not tools
        self.assertFalse({"get_stream_mjpg", "get_snapshot_jpg", "get_api_ws"} & names)
        status = next(t for t in tools if t["name"] == "get_api_status")
        self.assertTrue(status["annotations"]["readOnlyHint"])
        self.assertFalse(status["annotations"]["destructiveHint"])

    def test_allowing_a_tag_adds_its_tools_and_marks_them(self):
        s = self.server(["moves"])
        tools = {t["name"]: t for t in self.rpc(s, "tools/list")["result"]["tools"]}
        slew = tools["post_api_mount_slew"]
        self.assertTrue(slew["annotations"]["destructiveHint"])
        self.assertFalse(slew["annotations"]["readOnlyHint"])
        self.assertTrue(slew["description"].startswith("[moves]"))
        self.assertNotIn("post_api_files_delete", tools, "destructive still needs its own --allow")
        self.assertIn("body", slew["inputSchema"]["properties"])
        s2 = self.server(["destructive", "control"])
        names = {t["name"] for t in self.rpc(s2, "tools/list")["result"]["tools"]}
        self.assertIn("post_api_files_delete", names)
        self.assertIn("put_api_site", names)
        self.assertIn("post_api_capture_stop", names, "control is settings and session together")
        self.assertNotIn("post_api_mount_slew", names)

    def test_settings_and_session_are_separate_and_a_sync_needs_moves(self):
        def names(allow):
            return {t["name"] for t in self.rpc(self.server(allow), "tools/list")["result"]["tools"]}
        settings = names(["settings"])
        self.assertIn("put_api_site", settings)
        self.assertIn("put_api_optics", settings)
        self.assertNotIn("post_api_capture_stop", settings, "a settings-only agent cannot stop a recording")
        self.assertNotIn("put_api_camera_control", settings, "nor change the live exposure")
        self.assertNotIn("post_api_storage_eject", settings)
        session = names(["session"])
        self.assertIn("post_api_capture_stop", session)
        self.assertIn("put_api_camera_control", session)
        self.assertNotIn("put_api_site", session)
        self.assertNotIn("post_api_mount_sync", names(["settings", "session"]), "a sync changes where the mount believes it points")
        self.assertIn("post_api_mount_sync", names(["moves"]))

    def test_a_call_goes_to_the_route_with_its_path_query_and_body(self):
        SEEN.clear()
        s = self.server(["control"])
        r = self.rpc(s, "tools/call", {"name": "get_api_status"})["result"]
        self.assertFalse(r["isError"])
        self.assertIn("9.9.9", r["content"][0]["text"])
        self.rpc(s, "tools/call", {"name": "get_api_files_list", "arguments": {"query": {"path": "2026-11-30"}}})
        self.assertEqual(SEEN[-1][:2], ("GET", "/api/files/list?path=2026-11-30"))
        self.rpc(s, "tools/call", {"name": "put_api_site", "arguments": {"body": {"latitude": 10.0, "longitude": -84.0}}})
        self.assertEqual(SEEN[-1][0:2], ("PUT", "/api/site"))
        self.assertEqual(json.loads(SEEN[-1][2]), {"latitude": 10.0, "longitude": -84.0})
        r = self.rpc(s, "tools/call", {"name": "get_api_datasheet_kind", "arguments": {"kind": "camera"}})["result"]
        self.assertEqual(SEEN[-1][1], "/api/datasheet/camera")
        r = self.rpc(s, "tools/call", {"name": "get_api_datasheet_kind", "arguments": {}})["result"]
        self.assertTrue(r["isError"] and "missing kind" in r["content"][0]["text"])

    def test_a_refusal_by_the_pi_is_an_error_result_and_a_tool_not_offered_cannot_be_called(self):
        SEEN.clear()
        s = self.server(["moves"])
        r = self.rpc(s, "tools/call", {"name": "post_api_mount_goto", "arguments": {"body": {"target": "sun"}}})["result"]
        self.assertTrue(r["isError"])
        self.assertIn("no mount connected", r["content"][0]["text"])
        before = len(SEEN)
        r = self.rpc(self.server(), "tools/call", {"name": "post_api_mount_goto", "arguments": {}})["result"]
        self.assertTrue(r["isError"])
        self.assertIn("not an offered tool", r["content"][0]["text"])
        # (the API description itself is fetched to know the tools; the refused call is not sent)
        self.assertEqual([p for (_, p, _, _) in SEEN[before:]], ["/api/openapi.json"], "the refused call was not sent to the Pi")

    def test_resources_and_prompts(self):
        s = self.server()
        uris = {r["uri"] for r in self.rpc(s, "resources/list")["result"]["resources"]}
        self.assertTrue({"skyctl://status", "skyctl://events", "skyctl://mount"} <= uris)
        r = self.rpc(s, "resources/read", {"uri": "skyctl://events"})["result"]["contents"][0]
        self.assertIn("capture_end", r["text"])
        names = {p["name"] for p in self.rpc(s, "prompts/list")["result"]["prompts"]}
        self.assertIn("why-did-the-recording-stop", names)
        m = self.rpc(s, "prompts/get", {"name": "is-guiding-holding"})["result"]["messages"][0]["content"]["text"]
        self.assertIn("Do not change anything", m)
        self.assertEqual(self.rpc(s, "prompts/get", {"name": "nope"})["error"]["code"], -32602)

    def test_the_old_resource_scheme_is_still_read_until_0_27(self):
        s = self.server()
        r = self.rpc(s, "resources/read", {"uri": "rustflare://events"})["result"]["contents"][0]  # rustflare-legacy
        self.assertEqual(r["uri"], "skyctl://events")
        self.assertIn("capture_end", r["text"])

    def test_the_password_is_sent_as_basic_auth(self):
        SEEN.clear()
        self.rpc(self.server(password="s3cret"), "tools/call", {"name": "get_api_status"})
        auth = [a for (_, p, _, a) in SEEN if p == "/api/status"][-1]
        self.assertEqual(base64.b64decode(auth.split()[1]).decode(), "skyctl:s3cret")

    def test_a_token_is_sent_as_a_bearer_token_and_wins_over_the_password(self):
        SEEN.clear()
        self.rpc(self.server(token="sk_d_abc123"), "tools/call", {"name": "get_api_status"})
        self.assertEqual([a for (_, p, _, a) in SEEN if p == "/api/status"][-1], "Bearer sk_d_abc123")
        SEEN.clear()
        self.rpc(self.server(password="s3cret", token="sk_d_abc123"), "tools/call", {"name": "get_api_status"})
        self.assertEqual([a for (_, p, _, a) in SEEN if p == "/api/status"][-1], "Bearer sk_d_abc123")
        SEEN.clear()
        self.rpc(self.server(), "tools/call", {"name": "get_api_status"})
        self.assertIsNone([a for (_, p, _, a) in SEEN if p == "/api/status"][-1])

    def test_an_unreachable_pi_is_an_error_not_a_crash(self):
        s = mcp.Server(mcp.Pi("http://127.0.0.1:9", timeout=2), [])
        r = self.rpc(s, "tools/list")
        self.assertEqual(r["error"]["code"], -32000)


class StartupTests(unittest.TestCase):
    def run_script(self, *args, stdin="", env=None):
        e = dict(os.environ); e.pop("SKYCTL_PASSWORD", None); e.pop("SKYCTL_TOKEN", None); e.update(env or {})
        return subprocess.run([sys.executable, os.path.join(HERE, "skyctl-mcp.py"), *args], input=stdin, capture_output=True, text=True, timeout=30, env=e)

    def test_it_refuses_to_offer_more_than_reading_to_a_pi_elsewhere_without_a_password(self):
        r = self.run_script("--url", "https://pi.example", "--allow", "moves")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("without a credential", r.stderr)
        self.assertNotEqual(self.run_script("--url", "http://127.0.0.1:1", "--allow", "bogus").returncode, 0)
        # reading needs no password, and a password makes the rest possible: both start (and end at once, with no input)
        self.assertEqual(self.run_script("--url", "https://pi.example").returncode, 0)
        self.assertEqual(self.run_script("--url", "https://pi.example", "--allow", "moves", env={"SKYCTL_PASSWORD": "x"}).returncode, 0)
        # a token from the environment or a file is a credential too, and is never taken from the command line
        self.assertEqual(self.run_script("--url", "https://pi.example", "--allow", "moves", env={"SKYCTL_TOKEN": "sk_d_x"}).returncode, 0)
        import tempfile
        with tempfile.NamedTemporaryFile("w", suffix=".token") as f:
            f.write("sk_d_fromfile\n")
            f.flush()
            self.assertEqual(self.run_script("--url", "https://pi.example", "--allow", "moves", "--token-file", f.name).returncode, 0)
        self.assertNotEqual(self.run_script("--url", "https://pi.example", "--allow", "moves", "--token", "sk_d_x").returncode, 0)

    def test_it_speaks_json_rpc_lines_on_stdio(self):
        httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler); httpd.password = None
        threading.Thread(target=httpd.serve_forever, daemon=True).start()
        url = f"http://127.0.0.1:{httpd.server_address[1]}"
        msgs = [{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}, {"jsonrpc": "2.0", "method": "notifications/initialized"},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"}]
        r = self.run_script("--url", url, stdin="\n".join(json.dumps(m) for m in msgs) + "\nnot json\n")
        httpd.shutdown()
        replies = [json.loads(l) for l in r.stdout.splitlines()]
        self.assertEqual([x["id"] for x in replies], [1, 2])
        self.assertGreater(len(replies[1]["result"]["tools"]), 20)


if __name__ == "__main__":
    unittest.main()
