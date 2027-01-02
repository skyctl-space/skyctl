# SkyCtl for Claude

[SkyCtl](https://skyctl.app) runs a camera and a telescope mount from a Raspberry Pi or a Linux computer. This plugin lets Claude read what it is doing and, only if you switch that on, run it.

## What you can ask

- "Is the telescope still guiding, and how is the recording going?"
- "Why did the recording stop last night?"
- "What is worth imaging tonight from my place, and does my plan fit before dawn?"
- "Show me what the camera sees. Is it in focus?"
- With recording allowed: "Record 60 seconds of the Sun and tell me if frames were dropped."
- With moving allowed: "Check whether we can go to M42 now. If so, point the telescope at it."

## Set it up

You need SkyCtl running on your network, Claude Code, and Python 3.9 or newer on the computer where Claude Code runs (on a Mac, `xcode-select --install` brings it).

1. Install the plugin. Claude Code asks for the SkyCtl address: the one in your browser when SkyCtl's page is open.
2. If SkyCtl has a password, make a token in SkyCtl under Settings, Security, For scripts and the MCP server, and paste it.
3. Leave the four "Allow" switches off to begin with. Claude can then look at everything and change nothing.

The plugin's server runs on your own computer and talks to SkyCtl over your network or your Tailscale network. It does not work in a chat on the web or on a phone, because Claude's servers cannot reach your telescope. For chats in the Claude desktop app, install the SkyCtl desktop extension instead: see the [documentation](https://skyctl.app/skyctl/manual/guide/claude/).

## What it may do

Each switch adds a group of tools. A tool that is switched off is not offered to Claude and cannot be called.

| Switch | Adds |
| --- | --- |
| None | Status, camera picture, event log, recordings, sky catalogue, plans. Read only |
| Changing settings | Imaging profile, optical setup, observing plans |
| Running a session | Recordings, connections, exposure, plate solving |
| Moving the telescope | Go to, tracking, guiding, focus, filter wheel, cooler, park, plan runs. The stop tools come with it |
| Deleting and powering off | Deleting recordings for good, power off when a recording ends |

Every tool that changes something is marked so that Claude asks you first, unless you have told Claude not to ask. Before a tool of the last two groups runs, the server also asks you itself, with the target, altitude and distance from the Sun that SkyCtl works out. If the question cannot be shown, or nobody answers, nothing moves and nothing is deleted. A stop never waits. SkyCtl's own refusals always apply: no moves while recording, nothing below the horizon, no other target close to the Sun.

**Safety.** Moving tools move real equipment. Use them only when the telescope is free to move and someone can reach it. Never point at the Sun without a solar filter on every telescope and finder on the mount.

## Data

The server sends requests only to the SkyCtl address you typed. What a tool returns goes into your conversation with Claude: the state of the equipment, file names, log lines, camera pictures, and the coordinates of your observing site when Claude looks at the site, the sky or the night. The plugin has no analytics, keeps no copy, and sends nothing to the SkyCtl project. The token is kept in Claude Code's credential store.

## Privacy Policy

<https://skyctl.app/skyctl/manual/guide/claude-privacy/>

## Help

Documentation and troubleshooting: <https://skyctl.app/skyctl/manual/guide/claude/>. Problems: <https://github.com/skyctl-space/skyctl/issues>. MIT licence.
