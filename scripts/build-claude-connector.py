#!/usr/bin/env python3
"""Builds what Claude installs to talk to a SkyCtl computer (ADR 0097, docs/project/claude-connector.md). Python 3 standard library only.

    python3 scripts/build-claude-connector.py [--out dist/claude]

Writes into the output folder:
    skyctl/                           the plugin folder, complete: this is what goes into the plugin's own small repository and is submitted to Anthropic's directory
    skyctl-claude-plugin-<v>.zip      the same as a file, for "Upload plugin"
    skyctl-<v>.mcpb                   the desktop extension for the Claude desktop app (double-click to install)

The sources are packaging/claude (manifest, README, skill) and scripts/skyctl-mcp.py with skyctl-mcp-tools.json (the server). The extension's manifest is
made from the plugin's, so the settings are written once. Files are named one by one: nothing that lies about in a folder (`._*`, `.DS_Store`) gets in.
"""
import argparse, json, os, re, sys, zipfile

REPO = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
SERVER = {"server/skyctl-mcp.py": "scripts/skyctl-mcp.py", "server/skyctl-mcp-tools.json": "scripts/skyctl-mcp-tools.json"}
SHARED = {"LICENSE": "LICENSE", "icon.png": "web/public/icon-512.png", **SERVER}
PLUGIN = {**{p: "packaging/claude/" + p for p in (".claude-plugin/plugin.json", ".mcp.json", "README.md", "skills/telescope-session/SKILL.md")}, **SHARED}


def read(path):
    with open(os.path.join(REPO, path), "rb") as f:
        return f.read()


def extension_manifest(plugin, mcp, tools):
    """The MCPB manifest (spec 0.3) from the plugin's manifest and its server entry."""
    server = mcp["mcpServers"]["skyctl"]
    run = {"command": server["command"], "args": [a.replace("${CLAUDE_PLUGIN_ROOT}", "${__dirname}") for a in server["args"]], "env": server["env"],
           # python.org's Python on Windows is `python`; `python3` there may only open the Store
           "platform_overrides": {"win32": {"command": "python"}}}
    return {
        "manifest_version": "0.3", "name": plugin["name"], "display_name": plugin["displayName"], "version": plugin["version"], "description": plugin["description"],
        "long_description": "Runs on this computer and talks to SkyCtl over your own network or your Tailscale network. Out of the box it only reads; four switches add changing settings, "
                            "running a session, moving the telescope, and deleting. Needs Python 3.9 or newer on this computer.",
        "author": plugin["author"], "repository": {"type": "git", "url": plugin["repository"] + ".git"}, "homepage": plugin["homepage"], "documentation": plugin["documentationUrl"],
        "support": plugin["supportUrl"], "icon": "icon.png", "license": plugin["license"], "keywords": plugin["keywords"], "privacy_policies": [plugin["privacyPolicyUrl"]],
        "server": {"type": "python", "entry_point": "server/skyctl-mcp.py", "mcp_config": run},
        "tools": [{"name": t["name"], "description": t["description"]} for t in tools],
        "compatibility": {"platforms": ["darwin", "win32", "linux"], "runtimes": {"python": ">=3.9"}},
        "user_config": plugin["userConfig"],
    }


def write_zip(path, files):
    """The same bytes for the same sources: names in order, a fixed date."""
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for name in sorted(files):
            info = zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0))
            info.compress_type, info.external_attr = zipfile.ZIP_DEFLATED, 0o644 << 16
            z.writestr(info, files[name])


def build(out):
    plugin_files = {name: read(src) for name, src in PLUGIN.items()}
    plugin, mcp = json.loads(plugin_files[".claude-plugin/plugin.json"]), json.loads(plugin_files[".mcp.json"])
    version = plugin["version"]
    said = re.search(rb'^VERSION = "([^"]+)"', plugin_files["server/skyctl-mcp.py"], re.M).group(1).decode()
    if said != version:
        sys.exit(f"scripts/skyctl-mcp.py says VERSION {said} and plugin.json says {version}: raise both together")
    manifest = extension_manifest(plugin, mcp, json.loads(plugin_files["server/skyctl-mcp-tools.json"]))
    ext_files = {name: read(src) for name, src in SHARED.items()}
    ext_files["manifest.json"] = (json.dumps(manifest, indent=2, ensure_ascii=False) + "\n").encode()

    folder = os.path.join(out, plugin["name"])
    # only ever clears a folder this script made
    if os.path.isdir(folder):
        if not os.path.isfile(os.path.join(folder, ".claude-plugin", "plugin.json")):
            sys.exit(f"{folder} is there and is not a plugin folder: not touched")
        for name in PLUGIN:
            if os.path.exists(os.path.join(folder, name)):
                os.remove(os.path.join(folder, name))
    for name, data in plugin_files.items():
        path = os.path.join(folder, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
    plugin_zip, ext = os.path.join(out, f"skyctl-claude-plugin-{version}.zip"), os.path.join(out, f"skyctl-{version}.mcpb")
    write_zip(plugin_zip, plugin_files)
    write_zip(ext, ext_files)
    return folder, plugin_zip, ext


if __name__ == "__main__":
    p = argparse.ArgumentParser(description="Builds the Claude plugin and the desktop extension.")
    p.add_argument("--out", default=os.path.join(REPO, "dist", "claude"))
    for made in build(os.path.abspath(p.parse_args().out)):
        print(made)
