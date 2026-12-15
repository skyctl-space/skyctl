# Remote access with Tailscale

Away from home, the box is reached through **Tailscale**: a private network ("tailnet") of your own devices. The box is never opened to the internet: no port is forwarded on your router, and nothing is exposed through a third-party service. SkyCtl does not install, sign in or serve anything until you tap the button for it, and it never turns on Tailscale **Funnel** (the feature that makes a machine reachable by anyone on the internet).

!!! note "Tested on simulators only"
    The steps below were built and tested against stand-ins for Tailscale and for the package manager. They have not yet been run with a real Tailscale account on a real box. Where the text says *unverified*, that is the point to watch on the first real try.

## What you need

- A **password** on the box first (Settings, Security): remote access refuses to start on an open box.
- A Tailscale account (free for personal use), and the Tailscale app on the phone or laptop you will use away from home, signed in to the same account.
- The box on the internet while you set it up (the install downloads Tailscale).

## The steps, in order

1. **Install.** SkyCtl adds Tailscale's own signed package source for your system and installs the `tailscale` package. It is done by a small program that runs as root, `skyctl-remote`, which knows exactly two jobs (install Tailscale; allow SkyCtl to drive it) and refuses anything else. Supported: Debian 12, Raspberry Pi OS (Debian 12), Ubuntu 22.04, 24.04 and 26.04, on arm64 and amd64. Another system is told so, and shown Tailscale's own instructions.
2. **Sign in.** SkyCtl runs `tailscale login` and shows you a link; open it on any device (the phone is the easy one) and approve the box in your Tailscale account.
3. **Turn on HTTPS in your tailnet** (once, in the Tailscale admin console, DNS page: *HTTPS Certificates*). Without it the box cannot serve a secure address, and SkyCtl says so instead of failing. Turning it on makes the machine's name appear in public certificate logs: give the box a neutral name first (not your name or your town).
4. **Serve.** SkyCtl runs `tailscale serve --bg --https=443 http://127.0.0.1:8081`. The box is then at `https://<box-name>.<your-tailnet>.ts.net`, for the devices in your tailnet only. Port 8081 is a second listener of SkyCtl on the box itself (not on the network) that always asks for a sign-in.

To undo: **Stop serving**, and **Sign out of Tailscale** (the box leaves your tailnet; you can also remove it in the Tailscale admin console).

## If the install does not work

When the box has no internet, the system is not one SkyCtl knows, or the package manager refuses, the answer carries the commands to copy and run yourself in a terminal on the box:

```sh
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale set --operator=skyctl
```

The second line lets SkyCtl (which runs as the account `skyctl`) run `tailscale login`, `serve` and `logout` without root. If SkyCtl runs as another account (`skyctl-user`), put that account's name there.

## Two doors, and a password first

The box listens on a second port that only the box itself can reach (`127.0.0.1:8081`); `tailscale serve` hands your tailnet's secure address to it. While the box has no password that port answers *remote access is off until this box has a password* to everything. Every request over the tailnet needs a signed-in session, a token, or a Tailscale login you have allowed. SkyCtl never turns on Tailscale's Funnel.

## Letting a Tailscale login in

An Admin can list Tailscale logins and give each one a role, **Device** or **Admin** (the Remote access page will do this; until it arrives it is `PUT /api/remote/identities`, see the API reference). A phone signed in to your tailnet as that login then opens the box without typing the password. A login that is not on the list gets nothing: it sees the sign-in page like anyone else, and so does a device that carries tags (it has no person). Roles are the ones above.

Good to know:

- The list is only ever set by an Admin and the box never adds a login by itself.
- Changing a role, or taking a login off the list, signs it out within a second.
- A **password reset** (the code, or the card's `skyctl-reset` file) empties the list along with every session and token, and stops `tailscale serve`, so no remote way in survives with the old grants. Neither reset runs `tailscale down`: an SSH session that came over the tailnet keeps working.
- For scripts, use a token: a login on the list is for people's browsers, which also check that a page that changes something is the box's own.
- To keep strangers out of your tailnet's view of the box, use Tailscale's own access rules (tag the box and allow only your devices) and **share** the machine with a friend rather than adding them to your tailnet.

## Safety rules the box keeps

- `install` and `login` are refused while a recording runs. The other actions do not touch the camera or the mount.
- Only an **Admin** may use these actions; each is recorded in the security log.
- **Funnel** is never called. If you (or someone with access to the box) turned it on, the answer carries a warning and the Remote access page shows it.
- Tailscale's own access rules decide who in your tailnet can reach the box. A good setup: tag the box (`tag:skyctl`), allow only your own devices to reach it, and **share the machine** with a friend instead of adding them to your tailnet.

## After a reboot (unverified)

`tailscale serve --bg` is meant to keep its setting, but this has not been checked on a real box. As a precaution SkyCtl notes that you turned serving on and, when it starts, applies it again if Tailscale no longer has it. If the secure address does not answer after a reboot, open Remote access and tap **Serve** again, and tell us.

## For scripts and agents

`POST /api/remote/tailscale/{install|login|serve|unserve|logout}` (tag `security`, role Admin): see the [API reference](../reference/api.md).
