# Privacy policy of the SkyCtl connector for Claude

This policy covers the SkyCtl plugin and desktop extension for Claude ("the connector"). It does not cover SkyCtl itself, or Claude.

**In short:** the connector runs on your computer, talks only to the SkyCtl address you type, and sends nothing to the SkyCtl project.

## What it handles

- **The settings you type:** the address of your SkyCtl computer, a token, and which groups of tools are allowed.
- **What Claude asks for from your SkyCtl computer:** the state of the equipment, camera pictures, log lines, names and details of recordings, observing plans, and the site's coordinates when Claude looks at the site, the sky or the night. The event log and the mount log are passed on as SkyCtl wrote them. They can contain serial numbers of your equipment, the coordinates of your site, and names and addresses from your network.

## How it is used and stored

- What a tool returns is handed to the Claude app, and becomes part of your conversation. That is its only use.
- The connector keeps no copy, writes no log and has no analytics.
- Claude's app stores your settings. The token is marked as a secret, so the app keeps it in its protected storage.

## Who receives it

- **Anthropic**, as part of your conversation with Claude, under [Anthropic's own privacy policy](https://www.anthropic.com/legal/privacy). Anthropic, not the SkyCtl project, decides how conversations are kept and used.
- **Nobody else.** The SkyCtl project receives nothing, and nothing is sold or shared.

The connector sends its requests to the address you typed and does not follow a redirection to another computer or port.

## How long it is kept

The connector itself keeps nothing after a request. Your settings stay until you remove the plugin or extension. A conversation stays as long as your Claude settings say.

## Your choices

- Leave the switches off, and the connector can only read.
- Take its access away at any time: SkyCtl, **Settings**, **Security**, sign the token out.
- Remove the plugin or extension in Claude.

## Contact

Questions about this policy: open an issue at <https://github.com/skyctl-space/skyctl/issues>. Do not put a token or your coordinates in an issue.

Last changed: 2026-12-30.
