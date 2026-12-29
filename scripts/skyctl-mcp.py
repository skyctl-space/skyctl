#!/usr/bin/env python3
"""An MCP (Model Context Protocol) server for a SkyCtl Pi: lets an agent monitor and debug a recorder, mount, tracker and guider.

    python3 scripts/skyctl-mcp.py --url http://skyctl.local:8080

Needs only the Python 3 standard library. It speaks MCP over stdio (newline-delimited JSON-RPC), so a client such as Claude Code or Claude Desktop
starts it as a command. Example, for Claude Code:

    claude mcp add skyctl -- python3 /path/to/scripts/skyctl-mcp.py --url http://skyctl.local:8080

**The tools are generated from the Pi's own API description** (`GET /api/openapi.json`, docs/reference/openapi.json): one tool per operation, named by
its operation id, so a route added to the recorder appears here after the next start with no change to this file. **Every operation carries a safety
tag** and the server only offers what it is allowed to:

    read, debug        offered by default (they never change anything; `debug` may write a debug snapshot into the logs)
    settings           --allow settings     (a configuration that can be changed back, nothing interrupted: the site, an optical setup, a profile, a buffer size)
    session            --allow session      (starts, stops or interrupts something: a recording, tracking, a connection, the camera or the drive, the live exposure)
    moves              --allow moves        (moves the mount or the focuser, changes where the mount believes it points (a sync), or switches the cooler)
    destructive        --allow destructive  (deletes files, arms a power-off of the Pi)
    test               --allow test         (simulator hooks)

`--allow control` is shorthand for `settings,session` (the name before the two were split). `--allow settings` is the safe thing to hand an agent that should
tune a session without being able to stop one.

A tool that is not offered cannot be called either. The tools carry MCP annotations (`readOnlyHint`, `destructiveHint`) so a client can ask a person before
a call. With any tag beyond read and debug allowed, and an address that is not this computer, a credential is required (or the server refuses to start).

The credential is a TOKEN (Settings, Security, For scripts and the MCP server: a value that starts `sk_d_`, a device that can do everything but change
security), read from --token-file or the SKYCTL_TOKEN environment variable and sent as `Authorization: Bearer`. The computer's password still works for one more
release (HTTP Basic, --password-file or SKYCTL_PASSWORD) and is what a token replaces: it stops being accepted in the release after 0.27.

**The connector** (`--connector`) is how the Claude plugin and the desktop extension start this file (packaging/claude, docs/guide/claude.md). It offers a
short list of purpose-built tools (skyctl-mcp-tools.json, beside this file) instead of one per operation, takes its settings from the environment
(SKYCTL_URL, SKYCTL_TOKEN, SKYCTL_ALLOW_SETTINGS, _SESSION, _MOVES, _DESTRUCTIVE = true) and never exits over a missing one: it starts, reads what it may and
says what is missing. Each of its tools names an operation of the Pi's description, and the Pi's own safety tag decides whether it may be called.

**Before a call that moves the telescope or deletes something** the person is asked by the server itself when the client can show a question (MCP elicitation);
a client that cannot is told by `destructiveHint`. The stops (`stop_mount` ...) are never held up, and come with `moves` even without `session`.

Resources: the status, the recent events, the mount conversation, the API description. Prompts: "why did the recording stop", "is guiding holding",
"what did the mount do". The token or the password is read from a file or the environment, never from the command line, where other users can see it.
"""
import argparse, base64, collections, json, os, re, ssl, sys, urllib.error, urllib.parse, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
# newest first: a client that asks for one of these gets it, any other gets the newest
PROTOCOLS = ("2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05")
ALWAYS = ("read", "debug")
SAFETY = ("read", "debug", "settings", "session", "moves", "destructive", "test")
# `control` is what settings and session were called together
ALIASES = {"control": ("settings", "session")}
MAX_TEXT = 100_000
# the connector answers people in a conversation: a long answer there costs more than it tells
MAX_TEXT_CONNECTOR = 40_000
MAX_IMAGE = 3_000_000
# what stops a motion that `moves` can start: offered with it, and never held up by a question
STOPS = {"post_api_mount_stop", "post_api_guiding_stop", "post_api_focuser_halt", "post_api_guide_stop", "post_api_rotator_halt", "post_api_polar_stop"}
API_DOCS = "https://github.com/skyctl-space/skyctl/blob/main/docs/reference/api.md"
# not JSON: a tool cannot return them
NOT_TOOLS = {"/api/ws", "/stream.mjpg", "/snapshot.jpg", "/files/{path}", "/api/files/archive", "/api/stack/thumb/{path}", "/api/docs"}

PROMPTS = {
    "why-did-the-recording-stop": ("Find out why a recording stopped.",
        "A SkyCtl recording stopped or never finished. Read the status (resource skyctl://status: capture.state, error, notices, camera) and the recent events "
        "(skyctl://events: look for capture_end, camera errors, buffer overruns, drive trouble, lost_frames, a power-off). Say what happened, when, and what to do about it. "
        "Do not change anything: call only tools tagged read or debug."),
    "is-guiding-holding": ("Judge whether the guider is holding the target.",
        "Read the status (guiding.state, guiding.error_px, guiding.held, guiding.dead_reckoning, tracking.lost, mount.tracking, sun, notices) and the recent events "
        "(tracking_lost, guiding_start, guiding_stop, dead_reckoning_start). Say whether the Sun or planet is held, how large the error is in pixels and arcseconds "
        "(guiding.error_px times the optics' scale), and what is wrong if it is not. Do not change anything."),
    "what-did-the-mount-do": ("Say what the mount did in the last minutes.",
        "Read the mount's conversation (skyctl://mount: every command sent and its answer, with times) and the status (mount, slewing, tracking, park, at_home). "
        "Say what it was asked to do, what it answered, and whether anything looks wrong (a refused command, a slow reply, a link that dropped). Do not change anything."),
}

RESOURCES = {
    "skyctl://status": ("The whole state of the recorder", "/api/status"),
    "skyctl://events": ("Recent events: captures, tracking, guiding, notices, errors", "/api/debug/events"),
    "skyctl://mount": ("Every mount command and its answer", "/api/debug/mount"),
    "skyctl://state": ("The debug state of the engine", "/api/debug/state"),
    "skyctl://openapi": ("The API description (OpenAPI 3.1)", "/api/openapi.json"),
}


# get_status: what each section takes from the status. Nothing here names the network, the access settings or the pairing codes.
SECTIONS = {
    "camera": ("camera", "roi", "filter_wheel", "rotator", "flat_cover", "camera_gave_up", "camera_sdk", "darks", "flats", "usb_trouble"),
    "mount": ("mount", "goto", "solve", "sky_sun", "sky_targets"),
    "tracking": ("tracking", "sun", "target", "occluder"),
    "guiding": ("guiding", "guide_params", "guide", "guide_camera"),
    "capture": ("capture", "after_burst", "calibration", "power_off", "cooler_off_when_done", "session_log"),
    "focus": ("focus", "focuser", "star_focus", "collimation"),
    "plan": ("plan_run", "filter_plan", "recentre", "run_recovery", "run_carried_on", "hand_run"),
    "optics": ("optics", "rig", "profile"),
    "flip": ("auto_flip", "flip", "flip_ask", "flip_help", "flip_target", "flip_autofocus", "flip_rotation", "last_flip"),
    "eclipse": ("eclipse", "eclipse_settings", "rehearsal", "occluder"),
    "live_stack": ("live_stack",),
    "power": ("power", "power_outputs", "power_off", "memory", "engine_stalled_s"),
    "site": ("site", "server_tz", "clock"),
}
OVERVIEW = ("version", "profile", "error", "notices", "engine_stalled_s", "usb_trouble", "camera_gave_up", "rig", "mount", "goto", "tracking", "guiding", "capture", "power_off",
            "plan_run", "run_recovery", "flip_ask", "flip_help")


def tidy(v):
    """The value without what says nothing (null, an empty list or object), without serial numbers, and without the observing site (`site_time` of the mount; the section `site` tells it when asked)."""
    if isinstance(v, dict):
        out = {k: tidy(x) for k, x in v.items() if "serial" not in k.lower() and k != "site_time"}
        return {k: x for k, x in out.items() if x is not None and x != {} and x != []}
    if isinstance(v, list):
        return [tidy(x) for x in v]
    return v


def status_view(status, section="overview"):
    if section != "overview":
        return tidy({k: status.get(k) for k in SECTIONS[section]})
    out = {k: status.get(k) for k in OVERVIEW}
    cam = status.get("camera")
    if cam:
        out["camera"] = {k: v for k, v in cam.items() if not isinstance(v, (dict, list))}
        out["camera"]["controls"] = {c["id"]: c.get("value") for c in cam.get("controls") or [] if "id" in c}
    out = tidy(out)
    # nothing connected is worth saying, an absent key is easily read as "not told"
    for k in ("camera", "mount"):
        out.setdefault(k, "not connected")
    return out


class SameHost(urllib.request.HTTPRedirectHandler):
    """Follows a redirect only to the same computer: the token goes with the request, so it must not go anywhere else."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        old, new = urllib.parse.urlparse(req.full_url), urllib.parse.urlparse(newurl)
        if new.hostname != old.hostname or (old.scheme == "https" and new.scheme != "https"):
            raise urllib.error.URLError(f"the computer sent the request on to another address ({new.scheme}://{new.hostname}), which was not followed")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


class Pi:
    """The HTTP side: one Pi, optionally with a password (and, for an https:// address, a certificate authority)."""

    def __init__(self, url, password=None, ca=None, insecure=False, timeout=30, token=None):
        self.url = url.rstrip("/")
        self.timeout = timeout
        # a token is the way in (a device, never an admin); the password is the old way (HTTP Basic), kept for one more release
        self.auth = ("Bearer " + token) if token else ("Basic " + base64.b64encode(("skyctl:" + password).encode()).decode()) if password else None
        self.ctx = None
        if self.url.startswith("https"):
            self.ctx = ssl.create_default_context(cafile=ca) if ca else ssl.create_default_context()
            if insecure:
                self.ctx.check_hostname = False
                self.ctx.verify_mode = ssl.CERT_NONE
        self.opener = urllib.request.build_opener(SameHost, *([urllib.request.HTTPSHandler(context=self.ctx)] if self.ctx else []))

    def request(self, method, path, query=None, body=None, headers=None):
        status, _, data = self.fetch(method, path, query, body, headers)
        return status, data.decode("utf-8", "replace")

    def fetch(self, method, path, query=None, body=None, headers=None):
        """(status, content type, bytes)"""
        url = self.url + path
        if query:
            url += "?" + urllib.parse.urlencode({k: (json.dumps(v) if isinstance(v, (dict, list, bool)) else v) for k, v in query.items()})
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(url, data=data, method=method)
        if data is not None:
            req.add_header("content-type", "application/json")
        if self.auth:
            req.add_header("authorization", self.auth)
        for k, v in (headers or {}).items():
            req.add_header(k, v)
        try:
            with self.opener.open(req, timeout=self.timeout) as r:
                return r.status, r.headers.get("content-type", ""), r.read()
        except urllib.error.HTTPError as e:
            return e.code, e.headers.get("content-type", ""), e.read()


def expand(tags):
    """The tags with an alias (`control`) replaced by what it stands for."""
    out = []
    for t in tags:
        out.extend(ALIASES.get(t, (t,)))
    return out


def is_local(url):
    host = urllib.parse.urlparse(url).hostname or ""
    return host in ("localhost", "127.0.0.1", "::1")


VERSION = "1.0.0"
NOT_CONFIRMED = "Not done: the person did not confirm it. Nothing was sent to the telescope."


def error(text):
    return {"isError": True, "content": [{"type": "text", "text": text}]}


def annotations(title, tag, read_only, stop=False):
    """MCP's hints from the safety tag. AGENTS.md: `settings`, `session`, `moves` and `destructive` need the owner, so they carry destructiveHint, the hint that makes a client ask."""
    return {"title": title, "readOnlyHint": read_only, "destructiveHint": not read_only and not stop and tag not in ("read", "debug", "test"),
            "openWorldHint": tag in ("moves", "destructive")}


class Server:
    """One tool per operation of the Pi's description."""

    def __init__(self, pi, allow=()):
        self.pi = pi
        self.allow = set(ALWAYS) | set(expand(allow))
        # asks the person a question through the client: set by the stdio loop once the client says it can show one
        self.ask = None
        self.can_ask = False
        self._tools = None
        self._spec = None

    def allowed(self, op_id, tag):
        return tag in self.allow or ("moves" in self.allow and op_id in STOPS)

    # ------------------------------------------------------------------ the tools, from the API description
    def spec(self):
        if self._spec is None:
            status, text = self.pi.request("GET", "/api/openapi.json")
            if status != 200:
                raise RuntimeError(f"the Pi answered {status} for /api/openapi.json: {text[:200]}")
            self._spec = json.loads(text)
        return self._spec

    def tools(self):
        if self._tools is not None:
            return self._tools
        out = {}
        for path, ops in self.spec()["paths"].items():
            for method, op in ops.items():
                tag = op.get("x-safety", (op.get("tags") or ["control"])[0])
                if not self.allowed(op["operationId"], tag) or path in NOT_TOOLS:
                    continue
                name = op["operationId"][:64]
                props, required = {}, []
                for prm in op.get("parameters", []):
                    props[prm["name"]] = {"type": "string", "description": f"In the path ({path})."}
                    required.append(prm["name"])
                if method == "get":
                    props["query"] = {"type": "object", "description": "Query parameters, when the description of the operation names any.", "additionalProperties": True}
                else:
                    props["body"] = {"type": "object", "description": f"The JSON body of this SkyCtl HTTP API operation: its description says which fields ({API_DOCS}).", "additionalProperties": True}
                out[name] = {
                    "name": name,
                    "description": f"[{tag}] {method.upper()} {path}: {op.get('summary', '')}\n{op.get('description', '')}"[:2000],
                    "inputSchema": {"type": "object", "properties": props, "required": required},
                    "annotations": annotations(op.get("summary", name)[:80], tag, read_only=tag == "read" or (tag == "debug" and method == "get"), stop=op["operationId"] in STOPS),
                    "_op": (method, path, tag),
                }
        self._tools = out
        return out

    def confirmed(self, tag, title, args):
        """Whether the person agrees to a call that moves the telescope or deletes something. True when the client cannot show a question: `destructiveHint` told it to ask."""
        if tag not in ("moves", "destructive") or not (self.can_ask and self.ask):
            return True
        said = "\n".join(f"{k}: {json.dumps(v, ensure_ascii=False)}" for k, v in (args or {}).items())
        warn = "This moves real equipment. Is the telescope free to move?" if tag == "moves" else "This cannot be undone."
        return self.ask(f"{title} ({self.pi.url})\n{said}\n{warn}".replace("\n\n", "\n"))

    def call(self, name, args):
        tool = self.tools().get(name)
        if tool is None:
            return {"isError": True, "content": [{"type": "text", "text": f"{name} is not an offered tool (not in the API description, or its safety tag is not allowed here: allowed {sorted(self.allow)})"}]}
        method, path, tag = tool["_op"]
        args = dict(args or {})
        for prm in tool["inputSchema"]["required"]:
            if prm not in args:
                return {"isError": True, "content": [{"type": "text", "text": f"missing {prm}"}]}
            value = urllib.parse.quote(str(args[prm]), safe="/" if prm == "path" else "")
            path = path.replace("{" + prm + "}", value)
        if name not in STOPS and not self.confirmed(tag, tool["annotations"]["title"], args.get("body") or {}):
            return error(NOT_CONFIRMED)
        status, text = self.pi.request(method.upper(), path, query=args.get("query"), body=args.get("body") if method != "get" else None)
        try:
            text = json.dumps(json.loads(text), indent=1, ensure_ascii=False)
        except ValueError:
            pass
        if len(text) > MAX_TEXT:
            text = text[:MAX_TEXT] + f"\n... (cut: {len(text)} characters)"
        return {"isError": not 200 <= status < 300, "content": [{"type": "text", "text": text if 200 <= status < 300 else f"HTTP {status}: {text}"}]}

    def instructions(self):
        return ("Monitor and debug a SkyCtl recorder. Start with the resource skyctl://status. Tools are tagged: [read] and [debug] never change anything; "
                "[settings], [session], [moves] and [destructive] are offered only when the person who started this server allowed them: ask them before you call one.")

    # ------------------------------------------------------------------ JSON-RPC
    def handle(self, msg):
        """One JSON-RPC message in, the response out (None for a notification)."""
        mid, method, params = msg.get("id"), msg.get("method"), msg.get("params") or {}
        if mid is None:
            return None  # notifications/initialized, notifications/cancelled: nothing to answer
        try:
            result = self.dispatch(method, params)
        except KeyError as e:
            return {"jsonrpc": "2.0", "id": mid, "error": {"code": -32602, "message": f"unknown {e}"}}
        except Exception as e:  # the Pi unreachable, a bad document: the client is told, the server stays up
            return {"jsonrpc": "2.0", "id": mid, "error": {"code": -32000, "message": str(e)}}
        if result is NotImplemented:
            return {"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": f"method not found: {method}"}}
        return {"jsonrpc": "2.0", "id": mid, "result": result}

    def dispatch(self, method, params):
        if method == "initialize":
            self.can_ask = "elicitation" in (params.get("capabilities") or {})
            asked = params.get("protocolVersion")
            return {"protocolVersion": asked if asked in PROTOCOLS else PROTOCOLS[0],
                    "capabilities": {"tools": {}, "resources": {}, "prompts": {}},
                    "serverInfo": {"name": "skyctl", "title": "SkyCtl", "version": VERSION},
                    "instructions": self.instructions()}
        if method == "ping":
            return {}
        if method == "tools/list":
            return {"tools": [{k: v for k, v in t.items() if k != "_op"} for t in self.tools().values()]}
        if method == "tools/call":
            return self.call(params["name"], params.get("arguments"))
        if method == "resources/list":
            return {"resources": [{"uri": u, "name": u.split("//")[1], "description": d, "mimeType": "application/json"} for u, (d, _) in RESOURCES.items()]}
        if method == "resources/read":
            uri = params["uri"]
            _, path = RESOURCES[uri]
            status, text = self.pi.request("GET", path)
            if status != 200:
                raise RuntimeError(f"HTTP {status}: {text[:200]}")
            return {"contents": [{"uri": uri, "mimeType": "application/json", "text": text[:MAX_TEXT]}]}
        if method == "prompts/list":
            return {"prompts": [{"name": n, "description": d} for n, (d, _) in PROMPTS.items()]}
        if method == "prompts/get":
            d, text = PROMPTS[params["name"]]
            return {"description": d, "messages": [{"role": "user", "content": {"type": "text", "text": text}}]}
        return NotImplemented


class Refused(Exception):
    """The Pi answered, and not with what was asked for: the text is for the person."""


class Connector(Server):
    """The purpose-built tools of skyctl-mcp-tools.json, for the Claude plugin and the desktop extension."""

    def __init__(self, pi, allow=(), withheld=()):
        super().__init__(pi, allow)
        self.withheld = sorted(withheld)
        with open(os.path.join(HERE, "skyctl-mcp-tools.json"), encoding="utf-8") as f:
            self.catalogue = {t["name"]: t for t in json.load(f)}

    def instructions(self):
        off = [t for t in SAFETY[2:6] if t not in self.allow]
        text = ("SkyCtl runs a camera and a telescope mount for solar, planetary and deep-sky imaging. get_status gives the present state; "
                "get_camera_picture shows what the camera sees. Tools that move the telescope act on real equipment that may be out of the user's sight.")
        if off:
            text += f" Switched off in the connector's settings, so not offered: {', '.join(off)}."
        return text + (" " + self.withheld_text() if self.withheld else "") + ("" if self.pi else " " + NO_ADDRESS)

    def withheld_text(self):
        return (f"{', '.join(self.withheld)} is switched on but held back, because no token is set: SkyCtl's Settings, Security, For scripts and the MCP server makes one.")

    # the list comes from the catalogue, so it is there (and the same) while the computer is off; the Pi's description is asked at the call
    def tools(self):
        if self._tools is None:
            self._tools = {n: self.describe(t) for n, t in self.catalogue.items() if self.allowed(t["operation"], t["tag"])}
        return self._tools

    @staticmethod
    def describe(t):
        read_only = t.get("read_only", t["tag"] in ALWAYS)
        return {"name": t["name"], "title": t["title"], "description": t["description"],
                "inputSchema": {"type": "object", "properties": {k: a["schema"] for k, a in t["args"].items()}, "required": t["required"], "additionalProperties": False},
                "annotations": annotations(t["title"], t["tag"], read_only, t.get("stop", False))}

    def spec(self):
        if self._spec is None:
            status, text = self.pi.request("GET", "/api/openapi.json")
            try:
                value = json.loads(text)
            except ValueError:
                value = None
            if status != 200:
                raise Refused(self.refusal(status, value, text))
            if not isinstance(value, dict) or "paths" not in value:
                raise Refused(f"What answers at {self.pi.url} is not SkyCtl. Check the address in the connector's settings.")
            self._spec = value
        return self._spec

    def operation(self, op_id):
        for path, ops in self.spec()["paths"].items():
            for method, op in ops.items():
                if op["operationId"] == op_id:
                    return method, path, op["x-safety"]
        return None

    def call(self, name, args):
        t = self.catalogue.get(name)
        if t is None:
            return error(f"There is no tool {name}.")
        if name not in self.tools():
            return error(self.withheld_text() if t["tag"] in self.withheld else f"{name} is switched off: it needs \"{t['tag']}\" switched on in the connector's settings.")
        if self.pi is None:
            return error(NO_ADDRESS)
        args = {k: v for k, v in (args or {}).items() if v is not None}
        bad = check_args(t, args)
        if bad:
            return error(bad)
        for k, a in t["args"].items():
            if "default" in a["schema"]:
                args.setdefault(k, a["schema"]["default"])
        try:
            return self.send(t, args)
        except Refused as e:
            return error(str(e))
        except (urllib.error.URLError, OSError) as e:
            why = getattr(e, "reason", e)
            return error(f"SkyCtl did not answer at {self.pi.url}: {why}. Check that the computer is on, that this one is on the same network (or Tailscale), and the address in the connector's settings.")

    def send(self, t, args):
        found = self.operation(t["operation"])
        if found is None:
            return error(f"This SkyCtl (version {self.spec()['info'].get('version')}) does not have {t['name']}. A newer version may.")
        method, path, tag = found
        # the Pi's own tag decides, in case it judges the operation more strictly than the catalogue
        if not self.allowed(t["operation"], tag):
            return error(f"{t['name']} is switched off: this SkyCtl says it needs \"{tag}\" switched on in the connector's settings.")
        query, body, headers = {}, dict(t.get("fixed", {})), {}
        for k, v in args.items():
            where, key = t["args"][k]["in"], t.get("rename", {}).get(k, k)
            if where == "path":
                path = path.replace("{" + key + "}", urllib.parse.quote(str(v), safe=""))
            elif where == "query":
                query[key] = v
            elif where == "body":
                body[key] = v
            elif where == "if-match":
                headers["if-match"] = f'"{v}"'
        if not t.get("stop") and not t.get("read_only") and not self.confirmed(tag, t["title"], args):
            return error(NOT_CONFIRMED)
        status, kind, data = self.pi.fetch(method.upper(), path, query, None if method == "get" else body, headers)
        if t.get("view") == "image":
            return self.image(status, kind, data)
        text = data.decode("utf-8", "replace")
        try:
            value = json.loads(text)
        except ValueError:
            value = None
        if not 200 <= status < 300:
            return error(self.refusal(status, value, text))
        if t.get("view") == "status" and isinstance(value, dict):
            value = status_view(value, args.get("section", "overview"))
            if not value:
                return {"isError": False, "content": [{"type": "text", "text": f"Nothing to report for {args['section']}: it is not in use."}]}
        if value == {}:
            text = "Done."
        elif value is not None:
            text = json.dumps(value, ensure_ascii=False, separators=(",", ":"))
        if len(text) > MAX_TEXT_CONNECTOR:
            text = text[:MAX_TEXT_CONNECTOR] + f"\n... (cut here: the answer has {len(text)} characters; ask for less)"
        return {"isError": False, "content": [{"type": "text", "text": text}]}

    def image(self, status, kind, data):
        if status == 204 or (status == 200 and not data):
            return {"isError": False, "content": [{"type": "text", "text": "There is no picture: the camera is not connected or has not taken one yet."}]}
        if status != 200:
            return error(self.refusal(status, None, data.decode("utf-8", "replace")))
        if len(data) > MAX_IMAGE:
            return error(f"The picture is too large to show here ({len(data) // 1000} kB). A smaller camera region makes a smaller one.")
        return {"isError": False, "content": [{"type": "image", "data": base64.b64encode(data).decode(), "mimeType": kind.split(";")[0] or "image/jpeg"}]}

    @staticmethod
    def refusal(status, value, text):
        said = value.get("error") if isinstance(value, dict) else None
        if status == 401:
            return "SkyCtl refused the token, or needs one. Make a new one in SkyCtl: Settings, Security, For scripts and the MCP server, and put it in the connector's settings. A password change revokes every token."
        return f"SkyCtl refused: {said or text[:500] or 'no reason given'} (HTTP {status})"

    def dispatch(self, method, params):
        if self.pi is None and method == "resources/read":
            raise RuntimeError(NO_ADDRESS)
        if method == "resources/list":
            # the API description is for programs: it is larger than a conversation should hold
            r = super().dispatch(method, params)
            return {"resources": [x for x in r["resources"] if x["uri"] != "skyctl://openapi"]}
        if method == "resources/read" and params["uri"] == "skyctl://status":
            r = super().dispatch(method, params)
            for c in r["contents"]:
                c["text"] = json.dumps(status_view(json.loads(c["text"])), ensure_ascii=False)
            return r
        return super().dispatch(method, params)


NO_ADDRESS = "No address is set. Put the address of the SkyCtl computer (the one in the browser when its page is open, for example http://skyctl.local:8080) in the connector's settings."
TYPES = {"string": str, "integer": int, "number": (int, float), "boolean": bool}


def check_args(t, args):
    """What is wrong with the arguments, or None: a mistake is told here in words, before anything is sent."""
    for k in t["required"]:
        if k not in args:
            return f"{k} is missing."
    for k, v in args.items():
        if k not in t["args"]:
            return f"{t['name']} has no argument {k}. It takes: {', '.join(t['args']) or 'none'}."
        s = t["args"][k]["schema"]
        if not isinstance(v, TYPES[s["type"]]) or (isinstance(v, bool) and s["type"] != "boolean"):
            return f"{k} must be of type {s['type']}."
        if "enum" in s and v not in s["enum"]:
            return f"{k} must be one of: {', '.join(s['enum'])}."
        if "pattern" in s and not re.search(s["pattern"], v):
            return f"{k} does not have the right form. {s['description']}"
        if isinstance(v, str) and not s.get("minLength", 0) <= len(v) <= s.get("maxLength", 1000):
            return f"{k} is too short or too long."
        if isinstance(v, (int, float)) and not isinstance(v, bool):
            # NaN and infinity compare false here, so they are refused as well
            if not s.get("minimum", float("-inf")) <= v <= s.get("maximum", 1e15) or v <= s.get("exclusiveMinimum", float("-inf")) or v >= s.get("exclusiveMaximum", float("inf")):
                return f"{k} is out of range."
    if "one_of" in t:
        given = [g for g in t["one_of"] if any(k in args for k in g)]
        if len(given) != 1 or any(k not in args for k in given[0]):
            return "Give exactly one of: " + "; ".join(" with ".join(g) for g in t["one_of"]) + "."
    return None


def setting(name, env=os.environ):
    """A setting from the environment; empty when the client left its placeholder in place because the person filled nothing in."""
    v = (env.get(name) or "").strip()
    return "" if v.startswith("${") else v


def clean_url(text):
    """The address as a person types it: `skyctl.local:8080`, or with a path behind it. None when it is not one."""
    if not text:
        return None
    u = urllib.parse.urlparse(text if "://" in text else "http://" + text)
    if u.scheme not in ("http", "https") or not u.hostname or u.username or u.password:
        return None
    return f"{u.scheme}://{u.netloc}"


def connector(env=os.environ):
    url, token = clean_url(setting("SKYCTL_URL", env)), setting("SKYCTL_TOKEN", env) or None
    want = {t for t in ("settings", "session", "moves", "destructive") if setting("SKYCTL_ALLOW_" + t.upper(), env).lower() in ("true", "1", "yes", "on")}
    held = want if want and not token and not (url and is_local(url)) else set()
    return Connector(Pi(url, token=token) if url else None, want - held, held)


class Stdio:
    """The conversation with the client: one JSON message a line. While the person is being asked, other messages wait their turn."""

    def __init__(self, server, source, sink):
        self.server, self.source, self.sink = server, source, sink
        self.waiting = collections.deque()
        self.asked = 0
        server.ask = self.ask

    def read(self):
        for line in iter(self.source.readline, ""):
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            if isinstance(msg, dict):
                return msg
        return None

    def write(self, msg):
        self.sink.write(json.dumps(msg) + "\n")
        self.sink.flush()

    def ask(self, message):
        """True only when the person says yes. A no, a closed question, a call that was cancelled and a client that went away are all a no."""
        self.asked += 1
        qid = f"ask-{self.asked}"
        self.write({"jsonrpc": "2.0", "id": qid, "method": "elicitation/create", "params": {"message": message, "requestedSchema": {"type": "object", "properties": {}}}})
        while True:
            msg = self.read()
            if msg is None:
                return False
            if msg.get("id") == qid and "method" not in msg:
                return (msg.get("result") or {}).get("action") == "accept"
            if msg.get("method") == "ping" and msg.get("id") is not None:
                self.write(self.server.handle(msg))
            elif msg.get("method") == "notifications/cancelled" and (msg.get("params") or {}).get("requestId") == self.current:
                return False
            else:
                self.waiting.append(msg)

    def run(self):
        while True:
            msg = self.waiting.popleft() if self.waiting else self.read()
            if msg is None:
                return
            if "method" not in msg:
                continue
            self.current = msg.get("id")
            reply = self.server.handle(msg)
            if reply is not None:
                self.write(reply)


def main():
    # Windows opens the pipes in its own code page: MCP is UTF-8
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    if sys.argv[1:] == ["--connector"]:
        return Stdio(connector(), sys.stdin, sys.stdout).run()
    p = argparse.ArgumentParser(description="MCP server for a SkyCtl Pi (stdio).")
    p.add_argument("--url", required=True, help="the Pi, for example http://skyctl.local:8080")
    p.add_argument("--ca", help="a CA certificate file to trust (for an https:// address)")
    p.add_argument("--insecure", action="store_true", help="do not check the Pi's certificate (an https:// address, when no CA file is at hand)")
    p.add_argument("--token-file", help="a file holding a token made in Settings, Security (or set SKYCTL_TOKEN): sent as a Bearer token")
    p.add_argument("--password-file", help="a file holding the Pi's password (or set SKYCTL_PASSWORD): the old way in, HTTP Basic, accepted for one more release")
    p.add_argument("--allow", default="", help="more safety tags to offer, comma separated: " + ", ".join(SAFETY[2:]) + " (control = settings and session)")
    a = p.parse_args()
    allow = [t.strip() for t in a.allow.split(",") if t.strip()]
    bad = [t for t in allow if t not in SAFETY and t not in ALIASES]
    allow = expand(allow)
    if bad:
        sys.exit(f"unknown safety tag {bad}: choose from {', '.join(SAFETY)} (or control)")
    password = open(a.password_file).read().strip() if a.password_file else os.environ.get("SKYCTL_PASSWORD")
    token = open(a.token_file).read().strip() if a.token_file else os.environ.get("SKYCTL_TOKEN") or None
    if set(allow) - set(ALWAYS) and not (password or token) and not is_local(a.url):
        sys.exit("refusing to offer settings, session, moves or destructive tools to a Pi that is not on this computer without a credential: set a password on the Pi, "
                 "make a token in Settings, Security, and give it here with --token-file or SKYCTL_TOKEN (the old way: --password-file or SKYCTL_PASSWORD)")
    server = Server(Pi(a.url, password, a.ca, a.insecure, token=token), allow)
    Stdio(server, sys.stdin, sys.stdout).run()


if __name__ == "__main__":
    main()
