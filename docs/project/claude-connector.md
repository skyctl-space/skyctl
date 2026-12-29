# The Claude connector: building, testing, listing

What it is and why it has this form: [ADR 0097](../adr/0097-the-claude-connector-is-a-local-server-in-a-plugin.md). For users: [SkyCtl in Claude](../guide/claude.md).

## The parts

| File | What it is |
| --- | --- |
| `scripts/skyctl-mcp.py` | The server. `--connector` is the mode the packages use |
| `scripts/skyctl-mcp-tools.json` | The tools: one line each, with the operation, its safety tag, title, description and arguments |
| `packaging/claude/` | The plugin's manifest, README and skill |
| `scripts/build-claude-connector.py` | Builds the plugin folder, its zip and the `.mcpb` into `dist/claude/` |

## Test

```sh
python3 scripts/test_skyctl_mcp.py
python3 scripts/test_skyctl_connector.py                                  # rules, calls, questions, packages; a mock Pi
python3 scripts/sim/claude-connector.py target/release/skyctl-server      # every tool, three simulated computers, about 40 s
claude plugin validate dist/claude/skyctl --strict
npx @anthropic-ai/mcpb info dist/claude/skyctl-<version>.mcpb
```

The scenario needs the sky pack for the three sky tools: `SKYCTL_SKY_PACK` names the folder that holds its `manifest.json`.

To try it in Claude Code: `claude --plugin-dir dist/claude/skyctl`, with a simulator's address.

## Add a tool

Add a line to `skyctl-mcp-tools.json` and a call to the scenario, which fails for a tool it never ran. The tag is the one in `api-routes.json`. Reading and changing are separate tools. Never add an argument that overrides a guard.

## A new version

Change `VERSION` in `skyctl-mcp.py` and `version` in `plugin.json` (the build refuses when they differ), build, test, copy `dist/claude/skyctl/` into the plugin's repository and attach the `.mcpb` to a SkyCtl release.

## Listing it in Claude's directory

Nothing has been submitted. The rules were read on 2026-12-28 and change often: read [Submitting a plugin](https://claude.com/docs/plugins/submit) and [Publishing](https://claude.com/docs/directory/publish) again first.

1. The owner of the project agrees to the name, to who holds the listing (the first organization to submit owns it), to the support address and to the text of the [privacy policy](../guide/claude-privacy.md).
2. The manual is published with *SkyCtl in Claude* and the privacy policy: the manifest links to both.
3. A small **public** repository on GitHub (for example `skyctl-space/claude-plugin`) with the contents of `dist/claude/skyctl/`. This repository is over the limit of 50 MiB.
4. Someone with a paid Claude plan, and with their GitHub account connected and push access to that repository, opens <https://claude.ai/directory/manage> and creates a plugin listing: source, validation, listing details, data handling, compliance, review and submit.
5. Reviewers need something to test against: a SkyCtl on the simulators with a token, or the steps to start one. Never a real telescope.
6. Expect a manual review: a server started with Python is always held for one.
7. After approval, press Publish.
