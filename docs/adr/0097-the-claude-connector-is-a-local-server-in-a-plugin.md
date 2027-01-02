# 0097. The Claude connector is a local server in a plugin, with a curated tool list

- Status: Proposed (built; simulators and Claude Code only; not submitted)
- Date: 2026-12-28

## Context

[ADR 0027](0027-api-description-and-agents.md) gave SkyCtl an MCP server for agents: one tool per operation of the API. We want a connector that a user finds in Claude's directory and installs without a terminal.

A SkyCtl computer sits on a home network or a private Tailscale network. A remote connector is called from Anthropic's servers over the public internet, so it cannot reach one, and [ADR 0069](0069-remote-access-is-tailscale-only-through-a-loopback-listener-that-always-authenticates.md) rules out opening the computer to the internet. Anthropic's directory no longer takes desktop extensions (MCPB) as listings; it lists a local server only inside a plugin (their documentation, read on 2026-12-28).

One tool per operation gives some 360 tools with generated names. That suits debugging. It is too much for a conversation, and the directory asks for narrow tools with clear titles.

## Decision

**The listing is a plugin that carries the local stdio server.** The same server is also packed as an `.mcpb` for chats in the Claude desktop app, as a download of our own.

**One server program, two ways to run.** `scripts/skyctl-mcp.py` keeps its behaviour. With `--connector` it reads its settings from the environment and offers the tools of `scripts/skyctl-mcp-tools.json`, a hand-written list in which each tool names one operation of the API.

**The safety tag decides, and the computer's own tag wins.** Each tool carries the tag of its operation in `api-routes.json`. Before every call other than a read, the server compares it with the tag the computer publishes now. Four switches (`settings`, `session`, `moves`, `destructive`) are off by default. `security` operations are never offered.

**Whoever may move the telescope may stop it.** The stops of the mount, the guiding and the focuser are tagged `session` or `moves`, but come with `moves` alone, are not marked destructive and never wait: not for a question, and not for another call in progress. A stop that gets no answer within 5 seconds says that it may not have arrived. A move that was asked for before the stop is dropped, and when the two were under way together the stop is sent once more.

**No move and no deletion without a yes to the server's own question.** For `moves` and `destructive` the server asks through MCP elicitation. An answer other than yes means the call is not sent. **A client that cannot show a question is refused**, in both ways of running the server. The client's own prompt is not enough: a person can set it to "always allow", and text in a tool's result could then lead the model to a Go to that nobody was asked about. There is no option that switches this off.

**The question is in the computer's words** ([ADR 0070](0070-go-to-a-coordinate-the-server-is-the-authority.md), R6). Before a Go to the server sends the same request with `check_only` and shows the target's name, its position, the altitude now and the distance from the Sun from that answer. A Go to that SkyCtl would refuse is refused without a question. A plan run shows the plan's name. Every value is shown on one line, without control or direction characters, so a name cannot add a line of its own. The Sun has its own question, about a solar filter on every telescope and finder, and `go_to_target` refuses the Sun under any name.

**Ending a recording asks while there is one.** `stop_recording`, `disconnect_camera` and `disconnect_mount` are `session` tools and normally ask nothing; while a recording is in progress they ask. A client that cannot show the question is let through here: nothing moves, and the frames taken are kept.

**Overrides stay on SkyCtl's page.** The connector has no argument for the near-Sun, below-horizon or clock overrides.

**The token stays with the computer it was made for.** Redirections to another host or port are not followed.

## Alternatives considered

- A remote connector through a relay run by the project: a service that can reach everybody's telescope, against ADR 0069.
- Tailscale Funnel or a port forward: puts equipment control on the public internet.
- Only the `.mcpb`: cannot be listed any more.
- All operations as tools: hundreds of tools, most of no use in a conversation.

## Consequences

- Claude on the web and on a phone cannot use it.
- A new route does not appear in the connector by itself; someone adds it to the list. `scripts/test_skyctl_connector.py` fails when a tool's operation or tag no longer matches the API.
- The user needs Python 3.
- An unattended agent cannot move the telescope or delete a recording, also with `scripts/skyctl-mcp.py --allow moves`. It can read, run a session and stop.
- `--allow moves` offers the seven stop operations, which needed `--allow session` before.
- The directory reviews from a repository of at most 50 MiB, and this one is larger, so the built plugin goes into a small repository of its own ([how](../project/claude-connector.md)).
