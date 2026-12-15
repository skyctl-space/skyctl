# Passwords, devices and who can do what

A new SkyCtl box has **no password**: anyone on your network who opens the page can move the mount, record, delete recordings and switch the box off. That is fine at a table in your own garden and not fine on a shared network, so while the box is open a chip on the picture says **No password · Set one** (with no cross: it stays until you set one), the gear in the header has one dot, and the status bar has a short advice you can dismiss.

Everything below is in **Settings (the gear), Security**.

## Two roles

| Role | Who | What it can do |
| --- | --- | --- |
| **Admin** | Someone who signs in with the password. While the box has no password, everyone is an Admin. | Everything a device can do, and also: change the password, add and remove devices and tokens, read the security log. |
| **Device** | A phone or browser that was added with a code, or a script with a token. | Move the mount, record, change settings and use every control on the page. It cannot change security. |

A device that opens Security sees the same page with the Admin-only controls **greyed**, and under them: *Only the person who knows the password can change this.* Its own **Sign out** stays.

## Set a password

Security, **Password**: type one (at least 8 characters; the box refuses the most common ones), tap **Set password**. **Show** reveals what you typed: there is no second field to retype it. You are signed in as soon as it is saved. The chip, the dot and the status-bar advice go away.

To **change** it, type the current password and the new one. Before you confirm, the page says what a change does: **every other device and every token is signed out**. Devices must sign in again with the new password or be added again, and scripts and the MCP server need a new token. The device you are using stays signed in.

On a plain `http://` page the password is not encrypted while you type it. That is normal on your own network. Away from home, do not open the box to the internet: use remote access through Tailscale (see *Remote access with Tailscale* below).

## Sign in

When the box has a password and this browser has no session, a **Sign in** sheet opens over the page you were on (it keeps its place). **Remember this phone** keeps you signed in for 30 days: turn it off on a phone that is not yours.

There is no exception for the computer the box runs on: with a password, every browser signs in, `localhost` too.

A wrong password says how many tries are left. After too many the field is greyed with a countdown, *Too many tries from this phone. Try again in 1:30.*: wait, or use another phone. The box itself is fine.

If many wrong passwords were tried from many places, the box slows sign-in for everyone who is not signed in yet (one try every 5 seconds) and the sheet says so: *Sign-in is being slowed ...*. A device that is already signed in is not held, and its status bar says *Sign-in is being throttled*. It clears by itself in a few minutes; a reset code is never held.

## Add a phone or tablet without typing the password

Security, **Add a device**. The page shows **six digits** and, behind **Show code (bright)** at night, a **QR code** (a bright square is a choice, not a surprise, beside dark-adapted eyes; in the day theme it shows at once). On the other device either:

- scan the QR code with the camera: the page asks *Connect to {box}?* and a name for this device (it starts as *iPhone*, *Android phone* ...); tap **Connect**; or
- open the box's address and choose **I have a 6-digit code** on the sign-in sheet, and type the digits.

The code works **once**, for 5 minutes (the countdown is on the page; **New code** makes another), and is burned after five wrong tries from anywhere. The page changes to *{name} is connected.* by itself. The new device is always a Device, never an Admin. If the box has no password there is nothing to pair with: the page says so and offers **Set a password**.

The QR code is drawn in your browser. The address it holds, with its secret, goes to nobody but the phone that scans it, and the phone's page takes the secret out of its address bar at once.

## Devices with access

Security lists the browsers that signed in and the devices that were added: name, where it connects from, last seen, role. **Sign out** next to one asks once and then takes its access away at once. The device you are using has no Sign out in the list (it has its own, under **This device**), so a tap cannot lock you out.

## Tokens for scripts

**For scripts and the MCP server**: give a token a name and an expiry (30, 90 or 365 days, or never) and tap **New token**. The value, which starts `sk_d_`, is shown **once**: copy it now. The box keeps only a fingerprint. On a page without the clipboard (plain http) there is no Copy button: the text is selected for you to copy by hand. A token is a Device. **Revoke** stops it at once.

## The security log

At the bottom of Security (Admin only): who signed in, who failed, who added or removed a device, with times and addresses. It never holds a password, a token, a code or a secret.

## If you forget the password

There is no email reset and no account: you have to be next to the box. Two ways, both on the sign-in sheet under **Forgot the password?**:

1. **With a keyboard or over SSH:** run `sudo skyctl-server --reset-password`. It prints a reset code that works for 15 minutes. On the sign-in sheet choose **I have a reset code**, type it and a new password.
2. **With the card:** switch the box off, take out the card, make an empty file named `skyctl-reset` in the card's boot folder, put the card back and start the box. It is open again, with no password.

Both ways sign every device out.

## Remote access with Tailscale

Away from home the box is reached through **Tailscale** and nothing else: a private network of your own devices, with no port opened on your router and no address on the public internet. SkyCtl never turns on Tailscale's **Funnel** (the public internet); if one is on, the Remote access page says so.

What the box does for this, in plain words:

- It listens on a second port that only the box itself can reach (`127.0.0.1:8081`); `tailscale serve` hands your tailnet's secure address, `https://<box>.<tailnet>.ts.net`, to it. The installing and signing in are done from Settings (the Remote access page arrives with the next release), never behind your back.
- **A password is needed first.** While the box has none, that second port answers *remote access is off until this box has a password* to everything. The password is also what you use if Tailscale is not available, and the way back in.
- Every request over the tailnet needs a signed-in session, a token, or a **Tailscale login you have allowed**.

### Letting a Tailscale login in

An Admin can list Tailscale logins and give each one a role, **Device** or **Admin** (the Remote access page will do this; until it arrives it is `PUT /api/remote/identities`, see the API reference). A phone signed in to your tailnet as that login then opens the box without typing the password. A login that is not on the list gets nothing: it sees the sign-in page like anyone else, and so does a device that carries tags (it has no person). Roles are the ones above.

Good to know:

- The list is only ever set by an Admin and the box never adds a login by itself.
- Changing a role, or taking a login off the list, signs it out within a second.
- A **password reset** (the code, or the card's `skyctl-reset` file) empties the list along with every session and token, and stops `tailscale serve`, so no remote way in survives with the old grants. Neither reset runs `tailscale down`: an SSH session that came over the tailnet keeps working.
- For scripts, use a token: a login on the list is for people's browsers, which also check that a page that changes something is the box's own.
- To keep strangers out of your tailnet's view of the box, use Tailscale's own access rules (tag the box and allow only your devices) and **share** the machine with a friend rather than adding them to your tailnet.
