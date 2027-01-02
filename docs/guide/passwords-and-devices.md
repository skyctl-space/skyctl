# Passwords, devices and who can do what

A new SkyCtl computer has **no password**: anyone on your network who opens the page can move the mount, record, delete recordings and switch the computer off. That is fine at a table in your own garden and not fine on a shared network, so while the computer is open a chip on the picture says **No password · Set one** (with no cross: it stays until you set one), the gear in the header has one dot, and the status bar has a short advice you can dismiss.

Everything below is in **Settings (the gear), Security**. The page starts with where the computer stands: **No password**, with the form to set one right under it, or **Protected**, with whether the connection is encrypted. Then come the devices with access (this one first), **Change password…**, **New token…**, and three folds: *Who can do what*, *If you forget it* and the *Security log*.

## Two roles

| Role | Who | What it can do |
| --- | --- | --- |
| **Admin** | Someone who signs in with the password. While the computer has no password, everyone is an Admin. | Everything a device can do, and also: change the password, add and remove devices and tokens, read the security log. |
| **Device** | A phone or browser that was added with a code, or a script with a token. | Move the mount, record, change settings and use every control on the page. It cannot change security. |

A device that opens Security sees the same page with the Admin-only controls **greyed**; the reason is said once at the top: *Only the person who knows the password can change this.* Under *Devices with access* it sees its own row, with its own **Sign out**, and *Only an Admin can see the list.* **New token…** says *Only an Admin can make tokens.*

## Set a password

At the top of Security, under **No password**: type one (at least 8 characters; the computer refuses the most common ones), tap **Set password**. **Show** reveals what you typed: there is no second field to retype it. You are signed in as soon as it is saved. The chip, the dot and the status-bar advice go away.

To **change** it, tap **Change password…**, type the current password and the new one (**Change password** stays greyed, with the reason under it, until both are there). Before you confirm, the page says what a change does: **every other device and every token is signed out**. Devices must sign in again with the new password or be added again, and scripts and the MCP server need a new token. The device you are using stays signed in. The current password is checked when you confirm, so a wrong one is said after that question.

On a plain `http://` page the password is not encrypted while you type it. That is normal on your own network. Away from home, do not open the computer to the internet: use remote access through Tailscale (see *Remote access with Tailscale* below).

## Sign in

When the computer has a password and this browser has no session, a **Sign in** sheet opens over the page you were on (it keeps its place). **Remember this phone** keeps you signed in for 30 days: turn it off on a phone that is not yours.

There is no exception for the computer the computer runs on: with a password, every browser signs in, `localhost` too.

A wrong password says how many tries are left. After too many the field is greyed with a countdown, *Too many tries from this phone. Try again in 1:30.*: wait, or use another phone. The computer itself is fine.

If many wrong passwords were tried from many places, the computer slows sign-in for everyone who is not signed in yet (one try every 5 seconds) and the sheet says so: *Sign-in is being slowed ...*. A device that is already signed in is not held, and its status bar says *Sign-in is being throttled*. It clears by itself in a few minutes; a reset code is never held.

## Add a phone or tablet without typing the password

Security, **Add a device**. The page shows **six digits** and, behind **Show code (bright)** at night, a **QR code** (a bright square is a choice, not a surprise, beside dark-adapted eyes; in the day theme it shows at once). On the other device either:

- scan the QR code with the camera: the page asks *Connect to {box}?* and a name for this device (it starts as *iPhone*, *Android phone* ...); tap **Connect**; or
- open the computer's address and choose **I have a 6-digit code** on the sign-in sheet, and type the digits.

The code works **once**, for 5 minutes (the countdown is on the page; **New code** makes another), and is burned after five wrong tries from anywhere. The page changes to *{name} is connected.* by itself. The new device is always a Device, never an Admin. If the computer has no password there is nothing to pair with: the page says so and offers **Set a password**.

The QR code is drawn in your browser. The address it holds, with its secret, goes to nobody but the phone that scans it, and the phone's page takes the secret out of its address bar at once.

## Devices with access

Security lists the device you are using first (marked **This device**, with its own **Sign out**), then the browsers that signed in and the devices that were added, then the tokens: name, how it got in (*Signed in with the password* or *Added with a code*), where it connects from, last seen, role. **Sign out** next to one asks once and then takes its access away at once. With two or more other devices, **Sign out every other device** asks once and signs them all out; this device and the tokens stay. **Add a device** is at the foot of the list.

## Tokens for scripts

**For scripts and the MCP server**: tap **New token…**, give the token a name and choose **Expires after** (30, 90 or 365 days, or never), and tap **New token**. The value, which starts `sk_d_`, is shown **once**: copy it now. The computer keeps only a fingerprint. On a page without the clipboard (plain http) there is no Copy button: the text is selected for you to copy by hand. A token is a Device. It is listed with the devices that have access, with when it was last used and when it expires; **Revoke** stops it at once.

## The security log

At the bottom of Security, folded (Admin only): who signed in, who failed (marked with a triangle), who added or removed a device and every other security change, in words, with times, names and addresses. The ordinary requests (each setting changed, each move) are behind **Show every request**. It never holds a password, a token, a code or a secret.

## If you forget the password

There is no email reset and no account: you have to be next to the computer. Two ways, both on the sign-in sheet under **Forgot the password?**:

1. **With a keyboard or over SSH:** run `sudo skyctl-server --reset-password`. It prints a reset code that works for 15 minutes. On the sign-in sheet choose **I have a reset code**, type it and a new password.
2. **With the card:** switch the computer off, take out the card, make an empty file named `skyctl-reset` in the card's boot folder, put the card back and start the computer. It is open again, with no password.

Both ways sign every device out.

## Remote access

Away from home the computer is reached through Tailscale, and only after it has a password. The steps, the safety rules and how to let a Tailscale login in without typing the password are in [Remote access with Tailscale](remote-access.md).
