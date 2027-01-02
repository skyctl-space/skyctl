#!/usr/bin/env python3
"""Every tool of the Claude connector against three simulated computers (no hardware): the Sun by day, recordings and devices, a plan run at night.

    python3 scripts/sim/claude-connector.py [path/to/skyctl-server]      ports: PORT (19661) and the next two

Builds the packages, starts the server FROM THE PACKAGED PLUGIN FOLDER as Claude does (stdio, settings in the environment), signs in with a token to a computer with
a password, and answers the server's questions as a person would. Exits non-zero when a tool fails or one was not run. The sky tools need the sky pack
(scripts/fetch-sky-pack.sh, or SKYCTL_SKY_PACK); without it they are listed as skipped. About a minute.
"""
import json, os, shutil, subprocess, sys, tempfile, threading, time, urllib.request

R = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
BIN = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(R, "target/release/skyctl-server"))
PORT = int(os.environ.get("PORT", "19661"))
WORK = tempfile.mkdtemp(prefix="skyctl-claude-")
CATALOGUE = {t["name"]: t for t in json.load(open(os.path.join(R, "scripts/skyctl-mcp-tools.json")))}
PACKS = os.environ.get("SKYCTL_SKY_PACK") or os.path.join(R, "vendor/.cache/sky-pack")
RAN, SKIPPED, FAILED, STARTED = set(), set(), [], []


class Fail(Exception):
    pass


class Box:
    """A simulated computer with a password, and the token made for the connector."""

    def __init__(self, name, port, longitude):
        self.name, self.url = name, f"http://127.0.0.1:{port}"
        d = os.path.join(WORK, name)
        os.makedirs(d + "/data")
        env = dict(os.environ, HOME=d, SKYCTL_STATE_DIR=d + "/state", SKYCTL_REMOTE_BIND="off", SKYCTL_SKY_PACK=PACKS)
        self.p = subprocess.Popen([BIN, "--bind", f"127.0.0.1:{port}", "--data-dir", d + "/data", "--config-file", d + "/c.json", "--web-dir", R + "/web/dist"],
                                  env=env, stdout=open(d + "/log", "w"), stderr=subprocess.STDOUT)
        STARTED.append(self.p)
        self.cookie = None
        until(lambda: self.http("GET", "hello"), "the server answers")
        self.http("PUT", "site", {"latitude": 10.0, "longitude": longitude})
        self.http("PUT", "auth/password", {"new": "simulated-telescope"})
        self.token = self.http("POST", "auth/tokens", {"label": "Claude", "expires_days": 30})["token"]

    def http(self, method, path, body=None):
        """The person at the page: signed in with the password."""
        h = {"content-type": "application/json", "origin": self.url}
        if self.cookie:
            h["cookie"] = self.cookie
        r = urllib.request.urlopen(urllib.request.Request(f"{self.url}/api/{path}", method=method, headers=h, data=None if body is None else json.dumps(body).encode()), timeout=20)
        if r.headers.get("set-cookie"):
            self.cookie = r.headers["set-cookie"].split(";")[0]
        return json.loads(r.read() or b"null")


class Claude:
    """The client's side of the conversation."""

    def __init__(self, folder, box, allow=(), token=True, asks=True):
        entry = json.load(open(folder + "/.mcp.json"))["mcpServers"]["skyctl"]
        config = {"url": box.url, "token": box.token if token else "", **{f"allow_{t}": str(t in allow).lower() for t in ("settings", "session", "moves", "destructive")}}

        def fill(s):
            for k, v in config.items():
                s = s.replace("${user_config." + k + "}", v)
            return s.replace("${CLAUDE_PLUGIN_ROOT}", folder)
        env = {**{k: v for k, v in os.environ.items() if not k.startswith("SKYCTL_")}, **{k: fill(v) for k, v in entry["env"].items()}}
        self.p = subprocess.Popen([entry["command"], *map(fill, entry["args"])], env=env, cwd=WORK, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        STARTED.append(self.p)
        self.n, self.questions, self.answer, self.stopped = 0, [], "accept", None
        self.hello = self.rpc("initialize", {"protocolVersion": "2025-11-25", "capabilities": {"elicitation": {}} if asks else {}, "clientInfo": {"name": "sim", "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        self.tools = {t["name"]: t for t in self.rpc("tools/list")["tools"]}

    def send(self, msg):
        self.p.stdin.write(json.dumps(msg) + "\n")
        self.p.stdin.flush()

    def rpc(self, method, params=None):
        self.n += 1
        self.send({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params or {}})
        while True:
            msg = json.loads(self.p.stdout.readline())
            if msg.get("method") == "elicitation/create":
                self.questions.append(msg["params"]["message"])
                if self.answer == "stop":  # the person does not answer; Claude is told to stop
                    self.send({"jsonrpc": "2.0", "id": "stop", "method": "tools/call", "params": {"name": "stop_mount"}})
                    continue
                self.send({"jsonrpc": "2.0", "id": msg["id"], "result": {"action": self.answer}})
            elif msg.get("id") == "stop":
                self.stopped = not msg["result"]["isError"]
            elif msg.get("id") == self.n:
                if "error" in msg:
                    raise Fail(f"{method}: {msg['error']}")
                return msg["result"]

    def raw(self, name, /, **args):
        r = self.rpc("tools/call", {"name": name, "arguments": args})
        c = r["content"][0]
        return r["isError"], c.get("text") if c["type"] == "text" else c

    def call(self, name, /, **args):
        """The tool must work; its answer, read as JSON when it is."""
        bad, said = self.raw(name, **args)
        RAN.add(name)
        if bad:
            FAILED.append(f"{name} {args}: {said}")
            print(f"  FAIL {name} {args}: {said}", flush=True)
            return None
        print(f"  ok   {name:26} {len(said) if isinstance(said, str) else 'picture ' + said['mimeType']}", flush=True)
        try:
            return json.loads(said) if isinstance(said, str) else said
        except ValueError:
            return said

    def status(self, section="overview"):
        return json.loads(self.raw("get_status", section=section)[1])


def until(what, name, seconds=40):
    end = time.time() + seconds
    while time.time() < end:
        try:
            v = what()
            if v:
                return v
        except (OSError, KeyError, TypeError):
            pass
        time.sleep(0.2)
    raise Fail(f"waited {seconds} s in vain: {name}")


def check(ok, name):
    print(("  ok   " if ok else "  FAIL ") + name, flush=True)
    if not ok:
        FAILED.append(name)


def longitude_where_it_is(hour):
    utc = (time.time() % 86400) / 3600
    return round(((hour - utc) * 15 + 180) % 360 - 180, 2)


def sun(folder, port):
    """The Sun: what is offered and refused, look, ask, move, guide, and a computer that goes away."""
    box = Box("sun", port, longitude_where_it_is(10))
    reader = Claude(folder, box)
    check(all(CATALOGUE[n]["tag"] in ("read", "debug") for n in reader.tools), "with every switch off only reading tools are offered")
    check(all(t["annotations"]["readOnlyHint"] for t in reader.tools.values()), "and all of them say readOnlyHint")
    bad, said = reader.raw("stop_recording")
    check(bad and "switched off" in said, "a tool that is switched off is refused in words")
    bad, said = Claude(folder, box, token=False).raw("get_status")
    check(bad and "token" in said, "without its token a computer with a password says that it needs one")
    bare = Claude(folder, box, allow=("moves",), token=False)
    check("go_to_sun" in bare.tools, "on this computer itself a switch needs no token")

    c = Claude(folder, box, allow=("settings", "session", "moves", "destructive"))
    check(set(c.tools) == set(CATALOGUE), "with every switch on every tool is offered")
    c.call("get_status")
    c.call("list_cameras")
    c.call("connect_camera", driver="simulator", id="sim0")
    c.call("connect_mount", driver="simulator")
    until(lambda: c.status()["camera"]["fps"] > 0, "the camera delivers")
    pic = c.call("get_camera_picture")
    check(isinstance(pic, dict) and pic["mimeType"] == "image/jpeg", "the camera picture is a picture")
    c.call("get_guide_picture")
    for s in ("overview", "camera", "mount", "tracking", "guiding", "capture", "focus", "plan", "optics", "flip", "eclipse", "live_stack", "power", "site"):
        bad, said = c.raw("get_status", section=s)
        check(not bad and "serial" not in said.lower(), f"get_status {s} ({len(said)} characters)")
    check("latitude" not in json.dumps(c.status()), "the overview does not tell the observing site")
    c.call("set_profile", profile="sun_ha")
    box.http("PUT", "optics", {"focal_length_mm": 400, "binning": 1})
    box.http("PUT", "optics/setups/Small%20refractor", {"focal_length_mm": 400, "pixel_size_um": 3.75, "aperture_mm": 60, "profile": "sun_ha"})
    c.call("use_optical_setup", name="Small refractor")
    for n in ("get_optical_setups", "get_sampling_report", "get_planet_advice", "get_storage", "get_calibration_library", "get_stacking_status", "get_next_eclipse", "measure_star_size"):
        c.call(n)
    c.call("set_camera_control", control="exposure_us", value=1500)
    until(lambda: c.status()["camera"]["controls"]["exposure_us"] == 1500, "the exposure is set")

    # a question is asked before a move, and a no is a no
    c.answer = "decline"
    bad, said = c.raw("go_to_sun")
    check(bad and "did not confirm" in said and "goto" not in c.status(), "a move the person declines is not made")
    c.answer = "stop"
    bad, said = c.raw("go_to_sun")
    # the two answers come in either order
    until(lambda: "goto" not in c.status() and c.stopped is not None, "the stop is answered")
    check(bad and "a stop came" in said and c.stopped and "goto" not in c.status(), "a stop during the question is carried out at once, and the move is dropped")
    c.answer = "accept"
    mute = Claude(folder, box, allow=("moves", "destructive"), asks=False)
    check(all("cannot show" in mute.raw(n)[1] for n in ("go_to_sun", "park_mount")) and not mute.raw("stop_mount")[0], "where nobody can be asked nothing moves, and a stop works")
    bad, said = c.raw("go_to_target", object_id="body:Sun")
    check(bad and "goto" not in c.status(), f"the Sun is not reached by another name: {said[:80]}")
    c.call("check_go_to", target="moon")
    asked = len(c.questions)
    # the simulator's computer may not know whether its clock is synchronised; the connector never overrides that check, so a refusal is told as it is
    c.call("go_to_sun")
    check(len(c.questions) == asked + 1 and "solar filter" in c.questions[-1] and "Altitude now" in c.questions[-1], "the person was asked before the move, with SkyCtl's numbers")
    until(lambda: c.status().get("goto"), "the Go to is running")
    c.call("stop_mount")
    check(len(c.questions) == asked + 1, "the stop asked nothing")
    until(lambda: not c.status()["mount"].get("slewing"), "the mount stands")
    c.call("go_to_sun")
    until(lambda: c.status()["mount"].get("tracking") and not c.status()["mount"].get("slewing"), "the mount is on the Sun")
    c.call("set_mount_tracking", enabled=True, rate="solar")
    c.call("start_target_tracking", mode="sun_disc")
    until(lambda: c.status().get("tracking"), "the Sun is followed")
    c.call("calibrate_guiding")
    until(lambda: c.status("guiding")["guiding"].get("calibration"), "guiding is calibrated", 60)
    until(lambda: c.status()["guiding"]["state"] != "calibrating", "the calibration has ended")
    c.call("start_guiding", center=True)
    until(lambda: c.status()["guiding"]["state"] not in ("off", "calibrating"), "guiding")
    c.call("stop_guiding")
    c.call("stop_target_tracking")
    until(lambda: not c.status().get("tracking"), "the Sun is no longer followed")
    c.call("park_mount")
    until(lambda: c.status()["mount"].get("park") == "parked", "the mount is parked", 60)
    c.call("unpark_mount")
    uris = [r["uri"] for r in c.rpc("resources/list")["resources"]]
    check(all(c.rpc("resources/read", {"uri": u})["contents"][0]["text"] for u in uris), f"the {len(uris)} resources can be read")

    # the computer goes away: the tools stay, and the answer says what to look at
    box.p.terminate()
    box.p.wait()
    bad, said = c.raw("get_status")
    check(bad and "did not answer" in said and len(c.rpc("tools/list")["tools"]) == len(CATALOGUE), "a computer that is off is told in words, and the tools stay")


def recording(folder, port):
    """Recordings and their files, the focuser, the filter wheel, the cooler."""
    box = Box("recording", port, longitude_where_it_is(10))
    c = Claude(folder, box, allow=("settings", "session", "moves", "destructive"))
    c.raw("connect_camera", driver="simulator", id="sim0")
    c.raw("connect_mount", driver="simulator")
    box.http("POST", "focuser/open", {"driver": "simulator", "id": "sim_eaf"})
    box.http("POST", "filter-wheel/open", {"driver": "simulator", "id": "0"})
    until(lambda: c.status()["camera"]["fps"] > 0, "the camera delivers")
    c.call("take_picture", name="one", format="fits")
    until(lambda: c.status()["capture"]["state"] == "idle", "the picture is saved")
    c.call("start_recording", name="film", seconds=60)
    until(lambda: c.status()["capture"]["state"] != "idle", "recording")
    c.call("set_power_off_when_done", enabled=False)
    c.call("pause_recording")
    until(lambda: c.status()["capture"]["paused"] and c.status()["capture"]["phase"] == "saved", "the recording is paused")
    c.call("resume_recording")
    until(lambda: c.status()["capture"]["state"] != "idle" and not c.status()["capture"]["paused"], "the recording goes on")
    bad, said = c.raw("go_to_target", target="moon")
    check(bad and "refused" in said, "SkyCtl refuses a Go to during a recording, and the reason is passed on")
    asked = len(c.questions)
    c.answer = "decline"
    bad, _ = c.raw("stop_recording")
    check(bad and len(c.questions) == asked + 1 and c.status()["capture"]["state"] != "idle", "a recording in progress is ended only after a yes")
    c.answer = "accept"
    c.call("stop_recording")
    until(lambda: c.status()["capture"]["state"] == "idle", "the recording has ended")
    top = c.call("list_recordings")
    check(any(e.get("type") == "day" for e in top["entries"]), "the day folder is listed")
    found = c.call("search_recordings", text="film")
    film = next(e["path"] for e in found["entries"] if e["path"].endswith(".ser"))
    folder_of = film.rpartition("/")[0]
    c.call("get_recording_details", path=film)
    c.answer = "decline"
    c.raw("delete_recording", path=film)
    c.answer = "accept"
    check("film" in c.raw("list_recordings", path=folder_of)[1], "a recording the person wants to keep is kept")
    c.call("delete_recording", path=film)
    check(film not in c.raw("list_recordings", path=folder_of)[1], "the deleted recording is gone")

    c.call("move_focuser", by=50)
    c.call("stop_focuser")
    until(lambda: not c.status("focus")["focuser"].get("moving"), "the focuser stands")
    c.call("autofocus", mode="refocus")
    c.call("stop_focuser")
    wheel = lambda: c.status("camera")["filter_wheel"]
    until(lambda: not wheel().get("moving"), "the filter wheel stands")
    name = next(n for n in wheel()["filters"] if n != wheel().get("filter"))
    c.call("select_filter", name=name)
    until(lambda: wheel().get("filter") == name, "the filter is in place")
    c.call("list_recent_events", n=20)
    c.call("get_mount_log", n=20)
    until(lambda: not (c.status("focus")["focuser"].get("autofocus") or {}).get("running"), "the autofocus has ended")
    # a solve needs the solver program, which a build machine does not have: the refusal has to say so
    bad, said = c.raw("plate_solve")
    RAN.add("plate_solve")
    check(not bad or ("solve" in said.lower() and "refused" in said), f"plate_solve: {said[:90]}")
    notices = c.status().get("notices") or []
    if notices:
        c.call("dismiss_notice", id=notices[0]["id"])
    else:
        bad, said = c.raw("dismiss_notice", id=1)
        RAN.add("dismiss_notice")
        check(isinstance(said, str), f"dismiss_notice with no notice: {said[:80]}")
    c.call("disconnect_mount")
    c.call("disconnect_camera")
    c.call("connect_camera", driver="simulator", id="sim_cooled")
    c.call("set_camera_cooler", on=True, target_c=-5)
    c.call("set_camera_cooler", on=False)


def night(folder, port):
    """The sky, and a plan that runs."""
    box = Box("night", port, longitude_where_it_is(24))
    c = Claude(folder, box, allow=("settings", "session", "moves"))
    check("delete_recording" not in c.tools, "deleting stays off when it is not switched on")
    c.call("set_profile", profile="deep_sky")
    c.call("connect_camera", driver="simulator", id="sim_cooled")
    c.call("connect_mount", driver="simulator")
    until(lambda: c.status()["mount"] != "not connected" and c.status()["camera"] != "not connected", "camera and mount are there")
    c.call("get_night_times")
    c.call("list_plans")
    plan = c.call("create_plan", name="Sim night")
    c.raw("search_sky_objects", text="M31")  # the first search is what loads the pack
    if box.http("GET", "sky/setup")["pack"]["state"] == "missing":
        SKIPPED.update({"search_sky_objects", "get_sky_object", "list_tonight_targets"})
        rev = box.http("GET", "sky/user-objects")["rev"]
        r = urllib.request.Request(box.url + "/api/sky/user-objects", method="POST", headers={"content-type": "application/json", "origin": box.url, "cookie": box.cookie, "if-match": f'"{rev}"'},
                                   data=json.dumps({"name": "Sim field", "ra_deg": (box.http("GET", "sky/setup")["lst_hours"] * 15 + 30) % 360, "dec_deg": 20}).encode())
        first = second = json.loads(urllib.request.urlopen(r).read())["object"]["id"]
    else:
        found = c.call("search_sky_objects", text="M31")
        check(found["objects"][0]["id"].startswith("dso:"), "M31 is found")
        tonight = c.call("list_tonight_targets", limit=5)
        c.call("get_sky_object", id=tonight["objects"][0]["id"])
        # what is high at the meridian now, so that the run can go there
        lst = box.http("GET", "sky/setup")["lst_hours"]
        near = sorted((o for o in json.loads(c.raw("list_tonight_targets", limit=50, min_altitude_deg=20)[1])["objects"]), key=lambda o: abs(o["transit"] - time.time() - 7200))
        first, second = near[0]["id"], near[1]["id"]
        check(lst >= 0, f"the targets are {first} and {second}")
    for target in (first, second):
        rev = c.call("get_plan", id=plan["id"])["rev"]
        c.call("add_plan_target", id=plan["id"], object_id=target, rev=rev)
    bad, said = c.raw("add_plan_target", id=plan["id"], object_id=first, rev=rev)
    check(bad and "refused" in said, "a plan that has changed meanwhile is not overwritten")
    c.call("set_active_plan", id=plan["id"])
    c.call("check_plan", id=plan["id"])
    c.call("check_go_to", object_id=first)
    c.call("go_to_target", object_id=first)
    until(lambda: not c.status()["mount"].get("slewing") and c.status()["mount"].get("tracking"), "the mount is on the target", 60)
    # the plan as a person would finish it on the page: short frames, no centring (it needs the solver program)
    form = box.http("GET", "plans/" + plan["id"])
    f = form["form"]
    for t in f["targets"]:
        t["centre_on_start"] = False
        t["blocks"] = [{"filter": None, "exposure_s": 1, "count": 20, "enabled": True}]
    f["start"], f["end"] = {"when_sun_below_deg": 0}, {"when_sun_above_deg": 0, "then": "park", "cooler_off": False}
    r = urllib.request.Request(f"{box.url}/api/plans/{plan['id']}", method="PUT", headers={"content-type": "application/json", "origin": box.url, "cookie": box.cookie, "if-match": f'"{form["rev"]}"'},
                               data=json.dumps({"name": "Sim night", "form": f}).encode())
    urllib.request.urlopen(r).read()
    c.call("start_plan_run", plan_id=plan["id"])
    run = lambda: c.status("plan").get("plan_run") or {}
    done = lambda: sum(x.get("done", 0) for x in run().get("frames", []))
    until(lambda: run().get("state") == "imaging" and done() > 0, "the first frame of the run")
    c.call("pause_plan_run")
    until(lambda: run().get("state") == "paused", "the run is paused")
    c.call("resume_plan_run")
    until(lambda: run().get("state") != "paused", "the run goes on")
    c.call("list_run_frames")
    c.call("skip_plan_target")
    until(lambda: run().get("target_index") == 2 and run().get("state") == "imaging", "the run is at the next target")
    c.call("end_plan_run")
    try:
        until(lambda: c.status()["mount"].get("park") == "parked", "the night has ended and the mount is parked", 60)
    except Fail as e:
        raise Fail(f"{e}: {run()}")
    c.call("get_plan_progress", id=plan["id"])


def main():
    folder = subprocess.run([sys.executable, os.path.join(R, "scripts/build-claude-connector.py"), "--out", WORK + "/out"], check=True, capture_output=True, text=True).stdout.splitlines()[0]

    def guarded(f, port):
        try:
            f(folder, port)
        except Exception as e:
            FAILED.append(f"{f.__name__}: {type(e).__name__}: {e}")
            print(f"  FAIL {f.__name__}: {type(e).__name__}: {e}", flush=True)
    threads = [threading.Thread(target=guarded, args=(f, PORT + i)) for i, f in enumerate((sun, recording, night))]
    try:
        for t in threads:
            t.start()
        for t in threads:
            t.join()
    finally:
        for p in STARTED:
            if p.poll() is None:
                p.kill()
        if FAILED:
            print("logs are in", WORK)
        else:
            shutil.rmtree(WORK, ignore_errors=True)
    missing = set(CATALOGUE) - RAN - SKIPPED
    if missing:
        FAILED.append(f"never run: {sorted(missing)}")
    print(f"\n{len(RAN)} of {len(CATALOGUE)} tools run, skipped for want of the sky pack: {sorted(SKIPPED) or 'none'}")
    for x in FAILED:
        print("FAIL:", x)
    return 1 if FAILED else 0


if __name__ == "__main__":
    sys.exit(main())
