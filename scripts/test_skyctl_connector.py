#!/usr/bin/env python3
"""Tests of the Claude connector (scripts/skyctl-mcp.py --connector, skyctl-mcp-tools.json, the packages) against a mock Pi that serves the committed API description.
Run: python3 scripts/test_skyctl_connector.py. With simulated devices: scripts/sim/claude-connector.py."""
import http.server, importlib.util, io, json, os, re, tempfile, threading, unittest, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, file))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


mcp, builder = load("mcp", "skyctl-mcp.py"), load("builder", "build-claude-connector.py")
OPENAPI = json.load(open(os.path.join(HERE, "..", "docs", "reference", "openapi.json")))
OPS = {op["operationId"]: (method, path, op["x-safety"]) for path, ops in OPENAPI["paths"].items() for method, op in ops.items()}
CATALOGUE = json.load(open(os.path.join(HERE, "skyctl-mcp-tools.json")))
ALL = ("settings", "session", "moves", "destructive")
STATUS = {"version": "9.9.9", "error": None, "site": {"latitude": 10.0, "longitude": -84.0}, "pairing": {"code": "123456"}, "wifi": {"ssid": "home"},
          "camera": {"name": "Cam", "serial": "S1", "fps": 30.0, "controls": [{"id": "gain", "value": 7.0, "min": 0}]},
          "mount": {"tracking": True, "site_time": {"pi": {"latitude_deg": 10.0}}}}


class Handler(http.server.BaseHTTPRequestHandler):
    seen, spec, elsewhere = [], OPENAPI, None

    def log_message(self, *a):
        pass

    def do_any(self):
        body = self.rfile.read(int(self.headers.get("content-length") or 0)).decode()
        path = self.path.split("?")[0]
        Handler.seen.append((self.command, self.path, json.loads(body) if body else None, {k.lower(): v for k, v in self.headers.items()}))
        kind, code, data = "application/json", 200, b"{}"
        if self.headers.get("authorization") == "Bearer revoked":
            code, data = 401, b'{"error":"sign in first"}'
        elif path == "/api/openapi.json":
            data = json.dumps(Handler.spec).encode()
        elif path == "/api/status":
            data = json.dumps(STATUS).encode()
        elif path == "/snapshot.jpg":
            kind, data = "image/jpeg", b"\xff\xd8picture"
        elif path == "/guide.jpg":
            code, data = 204, b""
        elif path == "/api/files/list":
            data = json.dumps({"names": ["x" * 100] * 1000}).encode()
        elif path == "/api/mount/park":
            code, data = 400, b'{"error":"no mount connected"}'
        elif path == "/api/box" and Handler.elsewhere:
            code = 307
        elif path == "/api/storage" and Handler.elsewhere:
            code = 302
        self.send_response(code)
        if code in (302, 307):
            self.send_header("location", Handler.elsewhere)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    do_GET = do_POST = do_PUT = do_DELETE = do_any


class Catalogue(unittest.TestCase):
    """The rules of Anthropic's directory and of AGENTS.md, for every tool."""

    def test_every_tool_is_an_operation_of_the_api_with_its_tag(self):
        for t in CATALOGUE:
            self.assertIn(t["operation"], OPS, t["name"])
            self.assertEqual(t["tag"], OPS[t["operation"]][2], f"{t['name']}: the tag of api-routes.json is the authority")
            self.assertNotIn(t["tag"], ("security", "test"), "the connector never touches passwords, devices or simulator hooks")

    def test_every_tool_is_marked_for_the_person(self):
        for t in CATALOGUE:
            d = mcp.Connector.describe(t)
            a = d["annotations"]
            self.assertTrue(d["title"] and a["title"], t["name"])
            self.assertRegex(t["name"], r"^[a-z_]{3,64}$")
            if t["tag"] in ("read", "debug"):
                self.assertEqual(OPS[t["operation"]][0], "get", f"{t['name']} reads")
                self.assertTrue(a["readOnlyHint"] and not a["destructiveHint"], t["name"])
            elif t["name"] == "check_go_to":
                self.assertEqual(t["fixed"], {"check_only": True}, "it is read only because it can only ask")
                self.assertTrue(a["readOnlyHint"])
            else:
                self.assertFalse(a["readOnlyHint"], t["name"])
                self.assertEqual(a["destructiveHint"], not t.get("stop", False), t["name"])

    def test_the_words_tell_the_truth(self):
        for t in CATALOGUE:
            self.assertGreaterEqual(len(t["description"]), 30, t["name"])
            self.assertLess(len(t["description"]), 500, t["name"])
        for n in ("go_to_target", "go_to_sun", "park_mount", "start_plan_run", "resume_plan_run", "skip_plan_target", "end_plan_run"):
            self.assertIn("MOVES THE TELESCOPE", next(t["description"] for t in CATALOGUE if t["name"] == n))

    def test_no_argument_overrides_a_guard_of_the_computer(self):
        for t in CATALOGUE:
            for k in [*t["args"], *t.get("rename", {}).values(), *t.get("fixed", {})]:
                self.assertNotRegex(k, r"^allow_|ticket|force|switched_on", t["name"])

    def test_the_arguments_fit_the_operation(self):
        for t in CATALOGUE:
            method, path, _ = OPS[t["operation"]]
            in_path = {t.get("rename", {}).get(k, k) for k, a in t["args"].items() if a["in"] == "path"}
            self.assertEqual(in_path, set(re.findall(r"{(\w+)}", path)), t["name"])
            for k, a in t["args"].items():
                self.assertIn(a["in"], ("path", "query", "body", "if-match", "local"))
                self.assertTrue(a["schema"]["description"], f"{t['name']} {k}")
                self.assertFalse(method == "get" and a["in"] == "body", t["name"])
            for k in t["required"]:
                self.assertIn(k, t["args"])

    def test_the_stops_are_the_stops(self):
        self.assertTrue(mcp.STOPS <= set(OPS))
        self.assertEqual({t["operation"] for t in CATALOGUE if t.get("stop")} - mcp.STOPS, set())


class WithPi(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=cls.httpd.serve_forever, daemon=True).start()
        cls.port = cls.httpd.server_address[1]
        cls.url = f"http://127.0.0.1:{cls.port}"

    @classmethod
    def tearDownClass(cls):
        cls.httpd.shutdown()
        cls.httpd.server_close()

    def setUp(self):
        Handler.seen, Handler.spec, Handler.elsewhere = [], OPENAPI, None

    def connector(self, *allow, url=None, token="sk_d_x"):
        return mcp.connector({"SKYCTL_URL": self.url if url is None else url, "SKYCTL_TOKEN": token, **{"SKYCTL_ALLOW_" + t.upper(): "true" for t in allow}})

    def said(self, c, tool, /, **args):
        r = c.call(tool, args)
        return r["isError"], r["content"][0].get("text")

    def sent(self):
        return [x for x in Handler.seen if x[1] != "/api/openapi.json"]


class Calls(WithPi):
    def test_each_switch_adds_its_tools_and_only_those(self):
        self.assertEqual({t["tag"] for t in CATALOGUE if t["name"] in self.connector().tools()}, {"read", "debug"})
        for tag in ALL:
            got = {t["tag"] for t in CATALOGUE if t["name"] in self.connector(tag).tools() and not t.get("stop")}
            self.assertEqual(got, {"read", "debug", tag})
        self.assertEqual(len(self.connector(*ALL).tools()), len(CATALOGUE))

    def test_who_may_move_the_mount_may_stop_it(self):
        self.assertIn("stop_mount", self.connector("moves").tools())
        self.assertNotIn("stop_recording", self.connector("moves").tools())
        self.assertNotIn("stop_mount", self.connector("settings").tools())
        # and the same for the server that offers every operation
        self.assertIn("post_api_mount_stop", mcp.Server(mcp.Pi(self.url), ["moves"]).tools())

    def test_a_tool_that_is_off_is_refused_and_nothing_is_sent(self):
        bad, said = self.said(self.connector(), "go_to_sun")
        self.assertTrue(bad and "moves" in said and "settings" in said)
        self.assertEqual(Handler.seen, [])

    def test_the_computers_own_tag_wins(self):
        spec = json.loads(json.dumps(OPENAPI))
        spec["paths"]["/api/profile"]["put"]["x-safety"] = "moves"
        Handler.spec = spec
        bad, said = self.said(self.connector("settings"), "set_profile", profile="moon")
        self.assertTrue(bad and "moves" in said)
        del spec["paths"]["/api/profile"]["put"]
        bad, said = self.said(self.connector("settings"), "set_profile", profile="moon")
        self.assertTrue(bad and "does not have" in said)
        self.assertEqual(self.sent(), [])

    def test_a_call_becomes_the_request(self):
        c = self.connector(*ALL)
        self.said(c, "go_to_target", target="moon")
        self.assertEqual(self.sent()[-1][:3], ("POST", "/api/mount/goto", {"target": "moon", "confirm": True}))
        self.assertEqual(self.sent()[-1][3]["authorization"], "Bearer sk_d_x")
        self.said(c, "check_go_to", ra_hours=5.5, dec_deg=-5)
        self.assertEqual(self.sent()[-1][2], {"ra_hours": 5.5, "dec_deg": -5, "check_only": True})
        self.said(c, "add_plan_target", id="a/b", object_id="dso:M31", rev=7)
        self.assertEqual(self.sent()[-1][:3], ("POST", "/api/plans/a%2Fb/targets", {"object_id": "dso:M31"}))
        self.assertEqual(self.sent()[-1][3]["if-match"], '"7"')
        self.said(c, "search_sky_objects", text="M 31")
        self.assertEqual(self.sent()[-1][1], "/api/sky/objects?q=M+31&limit=10")
        self.said(c, "pause_plan_run")
        self.assertEqual(self.sent()[-1][1], "/api/run/active/pause")

    def test_wrong_arguments_are_told_before_anything_is_sent(self):
        c = self.connector(*ALL)
        for name, args in (("go_to_target", {}), ("go_to_target", {"target": "moon", "object_id": "dso:M31"}), ("go_to_target", {"ra_hours": 5}), ("go_to_target", {"target": "sun"}),
                           ("go_to_target", {"ra_hours": 24, "dec_deg": 0}), ("go_to_target", {"ra_hours": float("nan"), "dec_deg": 0}), ("go_to_target", {"target": "moon", "allow_below_horizon": True}),
                           ("move_focuser", {"to": True}), ("move_focuser", {"to": 1.5}), ("start_recording", {"name": "x"}), ("set_camera_cooler", {"on": "yes"}), ("delete_recording", {"path": ""}),
                           ("add_plan_target", {"id": "x", "object_id": "body:Sun", "rev": 1}), ("no_such_tool", {})):
            bad, said = self.said(c, name, **args)
            self.assertTrue(bad and len(said) > 10, (name, args, said))
        self.assertEqual(self.sent(), [])

    def test_the_status_is_short_and_keeps_private_things_out(self):
        for section in ("overview", "camera", "mount"):
            _, said = self.said(self.connector(), "get_status", section=section)
            for word in ("serial", "latitude", "123456", "ssid", "null"):
                self.assertNotIn(word, said, section)
        self.assertEqual(json.loads(self.said(self.connector(), "get_status")[1])["camera"]["controls"], {"gain": 7.0})
        self.assertIn("latitude", self.said(self.connector(), "get_status", section="site")[1])
        self.assertIn("Nothing to report", self.said(self.connector(), "get_status", section="plan")[1])
        sections = next(t for t in CATALOGUE if t["name"] == "get_status")["args"]["section"]["schema"]["enum"]
        self.assertEqual(set(sections), {"overview", *mcp.SECTIONS})
        known = set(OPENAPI["components"]["schemas"]["Status"]["properties"])
        self.assertEqual({k for keys in (*mcp.SECTIONS.values(), mcp.OVERVIEW) for k in keys} - known, set(), "each key is one of the status")

    def test_pictures_and_long_answers(self):
        c = self.connector()
        pic = c.call("get_camera_picture", {})["content"][0]
        self.assertEqual((pic["type"], pic["mimeType"]), ("image", "image/jpeg"))
        self.assertEqual(self.said(c, "get_guide_picture"), (False, "There is no picture: the camera is not connected or has not taken one yet."))
        _, said = self.said(c, "list_recordings")
        self.assertLess(len(said), mcp.MAX_TEXT_CONNECTOR + 200)
        self.assertIn("cut here", said)

    def test_a_refusal_carries_its_reason(self):
        self.assertEqual(self.said(self.connector("moves"), "park_mount"), (True, "SkyCtl refused: no mount connected (HTTP 400)"))
        bad, said = self.said(self.connector(token="revoked"), "get_status")
        self.assertTrue(bad and "Settings, Security" in said)

    def test_no_address_no_computer_and_something_else_there(self):
        for url in ("", "${user_config.url}", "ftp://x", "http://a:b@host"):
            c = self.connector(url=url)
            bad, said = self.said(c, "get_status")
            self.assertTrue(bad and "No address" in said, url)
            self.assertGreater(len(c.tools()), 20, "the tools are there all the same")
        self.assertIn("did not answer", self.said(self.connector(url="127.0.0.1:9"), "get_status")[1])
        Handler.spec = ["not", "SkyCtl"]
        self.assertIn("is not SkyCtl", self.said(self.connector(), "get_status")[1])
        self.assertEqual(mcp.clean_url("skyctl.local:8080/#settings"), "http://skyctl.local:8080")
        self.assertEqual(mcp.clean_url("https://scope.example.ts.net/"), "https://scope.example.ts.net")

    def test_switches_are_held_back_without_a_token_unless_it_is_this_computer(self):
        c = self.connector("moves", url="http://skyctl.local", token="")
        self.assertNotIn("go_to_sun", c.tools())
        self.assertIn("token", self.said(c, "go_to_sun")[1])
        self.assertIn("held back", c.instructions())
        self.assertIn("go_to_sun", self.connector("moves", token="").tools())
        self.assertNotIn("go_to_sun", mcp.connector({"SKYCTL_URL": self.url, "SKYCTL_ALLOW_MOVES": "${user_config.allow_moves}"}).tools())

    def test_the_token_never_goes_to_another_computer(self):
        # "localhost" and "127.0.0.1" are two names, so this stands for another host
        Handler.elsewhere = f"http://localhost:{self.port}/api/status"
        bad, said = self.said(self.connector(), "get_storage")
        self.assertTrue(bad and "another address" in said, said)
        self.assertEqual([x[1] for x in self.sent()], ["/api/storage"])
        Handler.elsewhere = f"{self.url}/api/tags"
        self.assertFalse(self.said(self.connector(), "get_storage")[0], "the same computer may send it on")


class Asking(WithPi):
    """The question before a move, over the line protocol."""

    def talk(self, answers, name="go_to_sun", capabilities=None, allow=ALL):
        call = {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": name, "arguments": {"path": "2026-01-01/a.ser"} if name == "delete_recording" else {}}}
        lines = [{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {"elicitation": {}} if capabilities is None else capabilities}}, call, *answers]
        out = io.StringIO()
        mcp.Stdio(self.connector(*allow), io.StringIO("".join(json.dumps(x) + "\n" for x in lines)), out).run()
        return [json.loads(x) for x in out.getvalue().splitlines()]

    def moved(self):
        return [x[1] for x in self.sent()]

    def test_yes_moves_and_everything_else_does_not(self):
        yes = {"jsonrpc": "2.0", "id": "ask-1", "result": {"action": "accept", "content": {}}}
        got = self.talk([yes])
        self.assertEqual(got[1]["method"], "elicitation/create")
        self.assertIn("real equipment", got[1]["params"]["message"])
        self.assertFalse(got[2]["result"]["isError"])
        self.assertEqual(self.moved(), ["/api/mount/goto-sun"])
        Handler.seen = []
        for no in ([{"jsonrpc": "2.0", "id": "ask-1", "result": {"action": "decline"}}], [{"jsonrpc": "2.0", "id": "ask-1", "result": {"action": "cancel"}}],
                   [{"jsonrpc": "2.0", "id": "ask-1", "error": {"code": -1, "message": "x"}}], [{"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 2}}], []):
            got = self.talk(no)
            self.assertTrue(got[-1]["result"]["isError"], no)
        self.assertEqual(self.moved(), [])

    def test_deleting_asks_too_and_names_the_file(self):
        got = self.talk([], "delete_recording")
        self.assertIn("2026-01-01/a.ser", got[1]["params"]["message"])
        self.assertIn("cannot be undone", got[1]["params"]["message"])
        self.assertEqual(self.moved(), [])

    def test_a_stop_and_a_check_and_a_recording_do_not_ask(self):
        for name in ("stop_mount", "stop_focuser", "stop_guiding", "stop_recording", "get_status"):
            self.assertEqual([x.get("method") for x in self.talk([], name)], [None, None], name)

    def test_a_client_that_cannot_show_a_question_is_told_by_the_hint(self):
        self.assertFalse(self.talk([], capabilities={})[1]["result"]["isError"])

    def test_messages_that_come_during_the_question_are_not_lost(self):
        got = self.talk([{"jsonrpc": "2.0", "id": 3, "method": "ping"}, {"jsonrpc": "2.0", "id": 4, "method": "prompts/list"}, {"jsonrpc": "2.0", "id": "ask-1", "result": {"action": "accept"}}])
        self.assertEqual([x["id"] for x in got], [1, "ask-1", 3, 2, 4])

    def test_the_version_of_the_protocol(self):
        c = self.connector()
        for asked, got in (("2025-06-18", "2025-06-18"), ("2099-01-01", mcp.PROTOCOLS[0])):
            self.assertEqual(c.handle({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": asked}})["result"]["protocolVersion"], got)
        self.assertEqual(c.handle({"jsonrpc": "2.0", "id": 1, "method": "server/discover"})["error"]["code"], -32601, "a newer client then uses initialize")


class Packages(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.folder, cls.zip, cls.ext = builder.build(cls.tmp.name)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_the_folder_is_complete_and_holds_nothing_else(self):
        names = {os.path.relpath(os.path.join(d, f), self.folder).replace(os.sep, "/") for d, _, fs in os.walk(self.folder) for f in fs}
        self.assertEqual({n for n in names if not os.path.basename(n).startswith("._")}, set(builder.PLUGIN))
        self.assertEqual(set(zipfile.ZipFile(self.zip).namelist()), set(builder.PLUGIN))
        for n in builder.PLUGIN:
            if not n.endswith(".png"):
                self.assertLess(os.path.getsize(os.path.join(self.folder, n)), 256 * 1024, "the directory holds a larger file for a reviewer")

    def test_both_packages_ask_for_the_same_settings_and_the_server_reads_them(self):
        plugin = json.load(open(os.path.join(self.folder, ".claude-plugin/plugin.json")))
        entry = json.load(open(os.path.join(self.folder, ".mcp.json")))["mcpServers"]["skyctl"]
        ext = json.loads(zipfile.ZipFile(self.ext).read("manifest.json"))
        self.assertEqual(ext["user_config"], plugin["userConfig"])
        self.assertEqual(set(re.findall(r"user_config\.(\w+)", json.dumps(entry["env"]))), set(plugin["userConfig"]))
        source = open(os.path.join(HERE, "skyctl-mcp.py"), encoding="utf-8").read()
        for name in entry["env"]:
            self.assertTrue(name in source or name.startswith("SKYCTL_ALLOW_"), name)
        for k, v in plugin["userConfig"].items():
            if k.startswith("allow_"):
                self.assertIs(v["default"], False, "every switch is off until the person turns it on")
        self.assertTrue(plugin["userConfig"]["token"]["sensitive"])
        self.assertEqual({t["name"] for t in ext["tools"]}, {t["name"] for t in CATALOGUE})
        self.assertIn(ext["server"]["entry_point"], zipfile.ZipFile(self.ext).namelist())
        self.assertTrue(all(u.startswith("https://") for u in ext["privacy_policies"]))

    def test_building_twice_gives_the_same_bytes(self):
        with tempfile.TemporaryDirectory() as d:
            again = builder.build(d)
            for a, b in zip((self.zip, self.ext), again[1:]):
                self.assertEqual(open(a, "rb").read(), open(b, "rb").read())


if __name__ == "__main__":
    unittest.main()
