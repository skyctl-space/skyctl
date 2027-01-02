# 0104. The apps' opt-in news feed is one static file on skyctl.app

- Status: Accepted (2027-01-02, the owner's decision)
- Date: 2027-01-02
- Related: skyctl-ios ADR 0012 and skyctl-android ADR 0012, "An opt-in news feed from skyctl.app", which make the apps' side of this decision

## Context

The phone and tablet apps ([skyctl-ios](https://github.com/skyctl-space/skyctl-ios), [skyctl-android](https://github.com/skyctl-space/skyctl-android)) were promised to call no server of ours. The owner wants one place for project news (a new release, a notarized Mac app, a new beta) instead of each box telling it in its own page, and the apps' start screen is where a new user looks first. The news must not become tracking, and the file must be safe to show: it comes from the internet.

## Decision

1. **One static file, `https://skyctl.app/news.json`,** built with the landing page from `site/landing/src/data/news.json` by `site/landing/src/news.mjs`. No server code, no per-request logic, no query parameters: the same bytes for everybody.
2. **The schema (version 1)** is `{ "version": 1, "updated", "items": [ { "id", "date", "title", "summary", "url", "min_app_version"? } ] }`, written at the top of `news.mjs`. Plain text only (no `<`, `>` or control characters), title at most 80 characters, summary at most 280, at most 20 items, newest first, `url` https on `skyctl.app`, `skyctl.space` or `github.com`. The build stops on an item that breaks a rule. A new optional field can be added without a new version; the apps ignore fields they do not know.
3. **The apps fetch it only if the person said yes** when asked at first launch (never on by default), with a plain GET over https: no cookies, no identifier, no query, a generic User-Agent with the app's name and version at most. At most once a day, or on a pull to refresh. They check the file again (the same limits and hosts), show the text as plain text, and open a link in the browser only on a tap.
4. **The owner curates the news; it is a communication channel, not an advertisement or an automatic changelog** (the owner's decision of 2027-01-02). No item is added per release by default. An item is added only when the owner has explicitly approved its text; a critical matter, such as a security bug that needs people to update, is the typical reason. No release script, workflow or agent adds, rewrites or removes an item on its own: a pull request that changes `site/landing/src/data/news.json` says in its body that the owner approved the exact text, and an agent asks first.
5. **The privacy page says so** (`/privacy/`, the apps' section): what is fetched, when, and that it is optional.

## Alternatives considered

- News inside each box's page: it needs the box online and updated, and repeats the same news in every box.
- A feed served by GitHub's API (releases of several repositories): several requests, rate limits, and text in Markdown that would have to be rendered.
- A push service: needs device tokens, which are identifiers.

## Consequences

An app user who says yes sends one request a day to GitHub Pages (through Cloudflare), which sees their IP address like any web request. Someone who can change the site can change the text the apps show, but only as plain text and links to three hosts. Adding an item is a pull request to `site/landing/src/data/news.json`, with the owner's approval of its text, and a rebuild of the site. Few items, rarely: people who said yes should never feel they signed up for marketing.
