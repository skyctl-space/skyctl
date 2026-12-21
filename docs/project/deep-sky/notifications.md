# Notifications: how a "needs you" reaches the owner's phone

A small design, written before anything is built. On 2026-12-20 the owner decided that alerts go through **one push service chosen in Settings, Notifications** ([unattended-nights.md](unattended-nights.md#decisions-owner-2026-12-20), decision 11), and approved this research. Settings, Notifications is *Coming soon* ([panels.md](panels.md)). Nothing here was tried: the facts about the services are from their public documentation as known on 2026-12-20, and each must be checked again before the build.

## What it has to do

* Send a *needs you* ([error-handling.md](error-handling.md#2-the-catalogue-of-failure-classes)) and the decisions of an unattended night (a fallback taken, an automatic recovery started) to a phone, an iPhone included, within seconds.
* Say a message that nobody has acknowledged at once and once more after 10 minutes (owner, 2026-12-21; [unattended-nights.md](unattended-nights.md#messages-that-reach-the-owner)), and stop when it is acknowledged or when what it was about is over.
* Work when the box's internet comes and goes (in a field it is often the owner's own phone hotspot), and do something sensible when there is none.
* Leak nothing: no secret in a log, the journal or a diagnostic bundle, and no private data in the message.

## The options

| Service | How the box sends | Account and secret | Self-hosted | iPhone | Acknowledgement | Cost and limits |
|---|---|---|---|---|---|---|
| **ntfy** (open source, Apache-2.0 and GPL-2.0) | one HTTPS POST of plain text to `https://<server>/<topic>`, with a title, a priority (1 to 5) and optional action buttons | none needed on the public server: the topic name is the secret (whoever knows it can read and send). A self-hosted or reserved topic can have an access token | yes (one binary). On iOS a self-hosted server still relays a wake-up through the public server for instant delivery | an app from the App Store; priority 5 is shown as urgent (not a "critical alert" that breaks through silent mode) | no receipt. An action button can call a URL from the phone (the box's own acknowledge route, reachable only over Tailscale, [ADR 0069](../../adr/0069-remote-access-is-tailscale-only-through-a-loopback-listener-that-always-authenticates.md)) | free on the public server, with a daily message limit per sender (to check); a paid tier exists |
| **Pushover** (hosted, closed) | one HTTPS POST with an application token and a user key | an account; the token and the key are secrets | no | an app (a one-time price per platform after a trial); its *emergency* priority repeats on the phone until acknowledged and may be a critical alert that sounds in silent mode | yes: an emergency message has a receipt the box can ask about, and it repeats by itself until acknowledged or it expires (up to 3 hours) | the app's price; a monthly message allowance per application (to check) |
| **Telegram bot** | HTTPS POST to the bot API with the bot's token and the chat id | a Telegram account with a phone number; the bot token is a secret | no | the Telegram app; an ordinary notification | possible: a button in the message; the box reads the answer by asking the API (no connection to the box needed) | free; the owner's account is tied to a phone number |
| Email (SMTP) | a mail server's credentials | a mailbox password or app password | either | the mail app; often delayed or grouped | no | free; slow and unreliable at night |
| Gotify, Signal, Home Assistant, Apprise | not first choices: Gotify has no iPhone app, Signal has no official bot interface, Home Assistant needs a home server, Apprise is a library that sends to the others | | | | | |

## When the box has no internet

* **Messages are kept, not lost.** Each message is a line of the run journal ([persistent-run.md](persistent-run.md), `escalation`), so it survives a restart. With no internet they wait; when a connection comes back, the box sends **one** summary ("While nobody could be told: 3 events; the run is now ...") rather than a burst of old repeats, and marks how old each part is. A message about something that is over is sent as over.
* **The honest limit**: when the box's internet is the owner's phone hotspot and the phone goes away, nothing can be sent. This is why the fallbacks of [unattended-nights.md](unattended-nights.md) never depend on a message being read.
* **Local cues** for a person who comes back to the rig: the status bar, the Glance card and *While you were away* ([ADR 0054](../../adr/0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md)). A buzzer or a light is not proposed: a buzzer needs hardware the box does not have and wakes neighbours, and a bright light spoils dark adaptation and pictures. Blinking the Pi's own activity light is possible later if the owner wants it.

## The secret and the message

* **Where the secret lives**: in the box's state folder next to the access store (`/var/lib/skyctl`, a file of its own, mode 0600, written with `write_durable`), never in the settings file the page reads, never in a sequence document.
* **Who sets it**: an Admin only, through a route with the `security` tag ([ADR 0065](../../adr/0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md)); the audit log records that it changed, not the value ([ADR 0067](../../adr/0067-the-audit-log.md)). A read returns it masked (the last 4 characters). *Send a test* checks it.
* **Never written out**: not in a log line, an event, the run journal (an `escalation` line names the channel and the result only) or the diagnostic bundle. The bundle's redaction (`scripts/skyctl-diag`, tested by `scripts/test_skyctl_diag.py`) gets the key names of this file added to its list, and a test.
* **An ntfy topic is a secret too**: the box makes it (a random 128-bit name, never a word a person picks) and shows it once as a QR code to subscribe from the phone.
* **The message** says what and when, never where: the target's name, the run's state and the time are fine; no site, no coordinates, no serial numbers, no addresses (the journal's privacy rule, ADR 0054). It is made from a key in the box's language ([ADR 0053](../../adr/0053-translate-the-interface-by-key-and-let-the-server-send-keys.md)).

## Acknowledgement and repeats

* A *needs you* is acknowledged by: reading it on any page of the box (as today), a button in the message where the service has one (ntfy's action to the box over Tailscale, Telegram's button), or Pushover's receipt.
* The repeat (at once and once after 10 minutes, decided 2026-12-21; the 30 minute and hourly steps of the first design are dropped as the default) is the box's own, so they are the same for every service; with Pushover's emergency priority the phone repeats as well, and the box's repeats then wait for the receipt.
* A repeat stops when the message is acknowledged, when its cause is over ("the capture drive is back"), or at the night's end, which sends one last summary.
* A message that fails to send is tried again three times in the background and never fails the run (`notify_failed`, [error-handling.md](error-handling.md)).

## The choice (owner, 2026-12-20)

The owner confirmed ntfy as the default on 2026-12-20. Still to check before the build: the public ntfy server's free limits, the iOS delivery path of a self-hosted ntfy server, and Pushover's prices.


* **Default: ntfy** (decided), on the public server by default and on the owner's own server if he has one. No account, no third party holding a password of ours, an open-source server that can be self-hosted, one HTTPS POST, and an iPhone app. Its topic is made by the box and shown as a QR code.
* **The alternative in the same section: Pushover**, for an owner who wants messages that ring in silent mode and are acknowledged on the phone (its emergency priority and receipts), at the price of an account and the app.
* One channel is active at a time, as decided. Telegram and email are not offered in the first build.

## Tests

* A fake push server in the tests (an HTTP listener that records what it receives): the message text has no private keys; the secret never appears in the logs, the events, the run journal or the diagnostic bundle of the same run (a search for it in every file the run wrote).
* The repeat schedule on a clock the test controls: at once and 10 minutes; stopped by an acknowledgement and by the cause ending.
* No internet: the server unreachable for an hour of the test clock, then reachable: one summary is sent, not the backlog.
* A restart in the middle: the schedule goes on from the run journal, with no message sent twice.

## Hardware checks

* An iPhone and an Android phone: the time from the box's POST to the notification, with the screen locked; how a priority-5 ntfy message and a Pushover emergency message look and sound in silent mode.
* The box on the owner's phone hotspot, the phone walked out of range and back: the summary arrives once.
