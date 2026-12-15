#!/usr/bin/env python3
"""An MCP (Model Context Protocol) server for a SkyCtl Pi: lets an agent monitor and debug a recorder, mount, tracker and guider.

    python3 scripts/skyctl-mcp.py --url http://astropi.local:8080

Needs only the Python 3 standard library. It speaks MCP over stdio (newline-delimited JSON-RPC), so a client such as Claude Code or Claude Desktop
starts it as a command. Example, for Claude Code:

    claude mcp add skyctl -- python3 /path/to/scripts/skyctl-mcp.py --url http://astropi.local:8080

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
security), read from --token-file or the SKYCTL_TOKEN environment variable and sent as `Authorization: Bearer`. The box's password still works for one more
release (HTTP Basic, --password-file or SKYCTL_PASSWORD) and is what a token replaces: it stops being accepted in the release after 0.27.

Resources: the status, the recent events, the mount conversation, the API description. Prompts: "why did the recording stop", "is guiding holding",
"what did the mount do". The token or the password is read from a file or the environment, never from the command line, where other users can see it.
"""
import argparse, base64, json, os, ssl, sys, urllib.error, urllib.parse, urllib.request

PROTOCOL = "2024-11-05"
ALWAYS = ("read", "debug")
SAFETY = ("read", "debug", "settings", "session", "moves", "destructive", "test")
# `control` is what settings and session were called together
ALIASES = {"control": ("settings", "session")}
MAX_TEXT = 100_000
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

    def request(self, method, path, query=None, body=None):
        url = self.url + path
        if query:
            url += "?" + urllib.parse.urlencode({k: (json.dumps(v) if isinstance(v, (dict, list, bool)) else v) for k, v in query.items()})
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(url, data=data, method=method)
        if data is not None:
            req.add_header("content-type", "application/json")
        if self.auth:
            req.add_header("authorization", self.auth)
        try:
            with urllib.request.urlopen(req, timeout=self.timeout, context=self.ctx) as r:
                return r.status, r.read().decode("utf-8", "replace")
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode("utf-8", "replace")


def expand(tags):
    """The tags with an alias (`control`) replaced by what it stands for."""
    out = []
    for t in tags:
        out.extend(ALIASES.get(t, (t,)))
    return out


def is_local(url):
    host = urllib.parse.urlparse(url).hostname or ""
    return host in ("localhost", "127.0.0.1", "::1")


class Server:
    def __init__(self, pi, allow=()):
        self.pi = pi
        self.allow = set(ALWAYS) | set(expand(allow))
        self._tools = None
        self._spec = None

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
                if tag not in self.allow or path in NOT_TOOLS:
                    continue
                name = op["operationId"][:64]
                props, required = {}, []
                for prm in op.get("parameters", []):
                    props[prm["name"]] = {"type": "string", "description": f"In the path ({path})."}
                    required.append(prm["name"])
                if method == "get":
                    props["query"] = {"type": "object", "description": "Query parameters, when the description of the operation names any.", "additionalProperties": True}
                else:
                    props["body"] = {"type": "object", "description": "The JSON body: the description of the operation says which fields.", "additionalProperties": True}
                read_only = tag in ALWAYS and not (method != "get" and tag == "debug")
                out[name] = {
                    "name": name,
                    "description": f"[{tag}] {method.upper()} {path}: {op.get('summary', '')}\n{op.get('description', '')}"[:2000],
                    "inputSchema": {"type": "object", "properties": props, "required": required},
                    "annotations": {"title": op.get("summary", name)[:80], "readOnlyHint": read_only, "destructiveHint": tag in ("moves", "destructive"), "openWorldHint": tag in ("moves", "destructive")},
                    "_op": (method, path, tag),
                }
        self._tools = out
        return out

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
        status, text = self.pi.request(method.upper(), path, query=args.get("query"), body=args.get("body") if method != "get" else None)
        try:
            text = json.dumps(json.loads(text), indent=1, ensure_ascii=False)
        except ValueError:
            pass
        if len(text) > MAX_TEXT:
            text = text[:MAX_TEXT] + f"\n... (cut: {len(text)} characters)"
        return {"isError": status >= 400, "content": [{"type": "text", "text": text if status < 400 else f"HTTP {status}: {text}"}]}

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
            return {"protocolVersion": params.get("protocolVersion") or PROTOCOL,
                    "capabilities": {"tools": {}, "resources": {}, "prompts": {}},
                    "serverInfo": {"name": "skyctl", "version": "1"},
                    "instructions": "Monitor and debug a SkyCtl recorder. Start with the resource skyctl://status. Tools are tagged: [read] and [debug] never change anything; "
                                    "[settings], [session], [moves] and [destructive] are offered only when the person who started this server allowed them: ask them before you call one."}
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
            if uri.startswith("rustflare://"):  # rustflare-legacy: the old scheme is accepted until 0.27
                uri = "skyctl://" + uri[len("rustflare://"):]  # rustflare-legacy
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


def main():
    p = argparse.ArgumentParser(description="MCP server for a SkyCtl Pi (stdio).")
    p.add_argument("--url", required=True, help="the Pi, for example http://astropi.local:8080")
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
    password = open(a.password_file).read().strip() if a.password_file else os.environ.get("SKYCTL_PASSWORD") or os.environ.get("RUSTFLARE_PASSWORD")  # rustflare-legacy: until 0.27
    token = open(a.token_file).read().strip() if a.token_file else os.environ.get("SKYCTL_TOKEN") or None
    if set(allow) - set(ALWAYS) and not (password or token) and not is_local(a.url):
        sys.exit("refusing to offer settings, session, moves or destructive tools to a Pi that is not on this computer without a credential: set a password on the Pi, "
                 "make a token in Settings, Security, and give it here with --token-file or SKYCTL_TOKEN (the old way: --password-file or SKYCTL_PASSWORD)")
    server = Server(Pi(a.url, password, a.ca, a.insecure, token=token), allow)
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
        except ValueError:
            continue
        reply = server.handle(msg)
        if reply is not None:
            sys.stdout.write(json.dumps(reply) + "\n")
            sys.stdout.flush()


if __name__ == "__main__":
    main()
