# SkyCtl in Claude

Claude can read what your telescope is doing and, if you allow it, run it. You ask in your own words: *is it still guiding?*, *why did the recording stop?*, *what is worth imaging tonight?* The connector is a small program that runs **on your own computer** and talks to SkyCtl over your network.

It starts read only: Claude can look at everything and change nothing until you turn a switch on.

## Which one to install

| You use | Install |
| --- | --- |
| Claude Code (terminal, or the Code tab of the desktop app) | The **SkyCtl plugin** |
| Chats in the Claude **desktop app** | The **desktop extension**, a file named `skyctl-<version>.mcpb` |
| Claude on the web or on a phone | Not possible. Those chats run on Claude's servers, which cannot reach a telescope on your network. Do not open SkyCtl to the internet for this |

Both contain the same server and ask for the same settings. Your computer has to reach SkyCtl: on the same network, or through [Tailscale](remote-access.md).

You need **Python 3.9 or newer** on that computer, as the command `python3`. On a Mac, `xcode-select --install` brings it; Linux has it. Windows has not been tested. Python's installer there names the command `python`: the desktop extension starts `python`, the plugin starts `python3`.

## Set it up

1. In SkyCtl, open **Settings**, **Security**, **For scripts and the MCP server**. Give the token a name, choose an expiry and tap **New token**. Copy the value, which starts with `sk_d_`: it is shown once. Without a password on SkyCtl you need no token for reading, but the switches below stay off until there is one.
2. Install:
    - **Plugin:** install *SkyCtl* from Claude's directory once it is listed there. From a copy of the source, run `python3 scripts/build-claude-connector.py` and start Claude Code with `claude --plugin-dir dist/claude/skyctl`.
    - **Desktop extension:** double-click the `.mcpb` file, or open Settings, Extensions in the Claude desktop app and choose the file.
3. Type the **SkyCtl address**: what your browser shows when SkyCtl's page is open, for example `http://skyctl.local:8080`. Paste the **token**.
4. Ask: *What is my telescope doing?*

## The switches

Each switch adds a group of tools. With a switch off, Claude is not offered those tools and cannot call them.

| Switch | What it adds |
| --- | --- |
| None | Status, camera picture, event log, recordings, sky catalogue, plans. Read only |
| **Allow changing settings** | Imaging profile, optical setup, observing plans |
| **Allow running a session** | Recordings, connecting the camera and mount, exposure, plate solving |
| **Allow moving the telescope** | Go to, tracking, guiding, focus, filter wheel, cooler, park, running a plan. Stopping the mount, the guiding and the focuser comes with it |
| **Allow deleting recordings and powering off** | Deleting files for good, power off when a recording ends |

Claude normally asks you before it uses a tool that changes something. That question is Claude's, and you can turn it off there. The connector therefore asks a second question of its own before every move and every deletion, and you cannot turn that one off. Before a Go to it shows what SkyCtl itself says: the target, its altitude now and its distance from the Sun. For the Sun it asks whether a solar filter is on every telescope and finder. While a recording is in progress, it also asks before ending it or disconnecting the camera or the mount.

If the question cannot be shown, or nobody answers it, nothing moves and nothing is deleted. Claude Code can show it. Whether chats in the desktop app can has not been checked: if they cannot, the moving and deleting tools refuse there and say so.

Stopping never waits, even while a question is open or Claude is busy with something else. A move that was still waiting for your answer is dropped.

SkyCtl's own rules hold for Claude as they do for you: no moves during a recording, nothing below the horizon, no other target close to the Sun. The connector has no way to override them; do that on SkyCtl's own page. Passwords, devices, Wi-Fi access and updates are never offered.

!!! warning "Moving tools move real equipment"
    Turn **Allow moving the telescope** on only while the telescope is free to move and someone can see it and stop it. Never point at the Sun without a solar filter on every telescope and finder on the mount.

## Things to ask

- *Is the telescope still guiding, and how is the recording going?*
- *Why did the recording stop last night?*
- *Show me what the camera sees. Is it in focus?*
- *What is worth imaging tonight from my place? Make a plan with the three best targets.* (needs **Allow changing settings**)
- *Record 60 seconds of the Sun and tell me if frames were dropped.* (needs **Allow running a session**)
- *Check whether we can go to M42 now, and if so, go there.* (needs **Allow moving the telescope**)

## If something does not work

| What Claude says | What to do |
| --- | --- |
| No address is set | Type the SkyCtl address in the settings of the plugin or extension |
| SkyCtl did not answer | Open the same address in a browser on this computer. Is SkyCtl on? Are you on its network, or is Tailscale connected? |
| SkyCtl wants a token, or does not accept it | Make a new one. Changing SkyCtl's password ends every token |
| The tool is switched off | Turn the switch on, then start a new conversation |
| This app cannot show the person a question | Move the telescope or delete on SkyCtl's own page, or use Claude Code |
| The stop may not have arrived | Use STOP on SkyCtl's page, or the mount's own hand controller or power switch |
| The switches are held back | SkyCtl has no password, or no token was given. Set a password, make a token |
| SkyCtl refused: ... | SkyCtl's own reason follows. It is the same rule as on its page |
| There are no SkyCtl tools at all | Python is missing: run `python3 --version` in a terminal |

To take Claude's access away, sign the token out in **Settings**, **Security**. It ends at once.

What leaves your computer is in the [privacy policy of the connector](claude-privacy.md). For the technical side, and for other MCP clients, see [Monitoring and debugging with an agent](../reference/agents.md).
