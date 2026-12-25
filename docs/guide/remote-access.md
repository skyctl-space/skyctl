# Remote access with Tailscale

*Linux only: remote access is not in the experimental Windows app ([what is supported](windows.md#features)).*

Away from home, the box is reached through **Tailscale**: a private network ("tailnet") of your own devices. The box is never opened to the internet: no port is forwarded on your router, and nothing is exposed through a third-party service. SkyCtl does not install, sign in or serve anything until you tap the button for it, and it never turns on Tailscale **Funnel** (the feature that makes a machine reachable by anyone on the internet).

!!! note "Tested remotely on a real box"
    Remote access over Tailscale was tested from outside the home network on a real box. Where the text says *unverified*, that step has not been checked on a real box yet; it is about a separate detail, not about remote access as a whole.

## Where it is in the app

**Settings, Remote access** (the gear, then *Remote access*) does all of the steps below from the page; nothing needs a terminal unless the install cannot do its job. The page shows where things stand and the one step that is next. The section is absent on a box whose software does not have remote access. While a recording runs, *Install* and *Sign in* are greyed with the reason written under them (they change the network connection); the rest works.

## What you need

- A **password** on the box first (Settings, Security): remote access refuses to start on an open box.
- A Tailscale account (free for personal use), and the Tailscale app on the phone or laptop you will use away from home, signed in to the same account.
- The box on the internet while you set it up (the install downloads Tailscale).

## The steps, in order

1. **Install.** SkyCtl adds Tailscale's own signed package source for your system and installs the `tailscale` package. It is done by a small program that runs as root, `skyctl-remote`, which knows exactly three jobs (install Tailscale; allow SkyCtl to drive it; do the first sign-in) and refuses anything else. Supported: Debian 12, Raspberry Pi OS (Debian 12), Ubuntu 22.04, 24.04 and 26.04, on arm64 and amd64. Another system is told so, and shown Tailscale's own instructions.
2. **Sign in.** The same root helper runs `tailscale up --operator=skyctl` (the permission for SkyCtl to drive Tailscale has to be given in the same command as the first sign-in: Tailscale keeps it per sign-in profile and forgets it when a new one is made) and SkyCtl shows you the link it prints; open it on any device (the phone is the easy one) and approve the box in your Tailscale account.
3. **Turn on HTTPS in your tailnet** (once, in the Tailscale admin console, DNS page: *HTTPS Certificates*). Without it the box cannot serve a secure address, and SkyCtl says so instead of failing. Turning it on makes the machine's name appear in public certificate logs: give the machine a neutral name first (not your name or your town). The page shows the exact name that will be published, `<machine name>.<your-tailnet>.ts.net`: it is the machine name Tailscale shows for the box, not the box's *Name* field in Settings, which is only a label for you. If *Settings, Box, Network name* can be changed (only a stock name such as `raspberrypi` can), the page offers that. If you chose the computer's host name yourself, SkyCtl does not rename it, and the page lists the other ways: in the Tailscale admin console choose *Machines*, the box's menu, *Edit machine name* (that name is the one in the certificate), or change the computer's own host name (for example `sudo hostnamectl set-hostname garden-scope`), then press *Check again*.
4. **Turn on remote access.** SkyCtl runs `tailscale serve --bg --https=443 http://127.0.0.1:8081`. The box is then at `https://<box-name>.<your-tailnet>.ts.net`, for the devices in your tailnet only. Port 8081 is a second listener of SkyCtl on the box itself (not on the network) that always asks for a sign-in.

To undo: **Turn off remote access**, and **Sign out of Tailscale** (the box leaves your tailnet; you can also remove it in the Tailscale admin console).

Buttons, as the page names them: *Install Tailscale*, *Sign in* (it shows a link and a QR code), *Turn on remote access*, *Turn off remote access*, *Sign out of Tailscale*. While the install runs, the page says so and for how long, and keeps looking at the box: you can leave it open or come back. A key that expires is flagged on the page: open the Tailscale admin console and choose *Disable key expiry* for the box, or it drops off your tailnet on that date.

## What the secure address gives you

The address `https://<box-name>.<your-tailnet>.ts.net` is a **secure page**, and browsers keep some features for secure pages only:

- **Location in place.** In the setup wizard and in Settings, Site, *Use this phone's location* asks the browser directly. On the plain `http://` address a phone is sent for a moment to a small page of the project and brought back; on the secure address there is no detour (the wizard says so), and the numbers are still shown for you to confirm before they are used.
- **Copy and share buttons.** *Copy link*, *Copy invitation* and the *Copy* buttons of a failed install work on both addresses; if a browser refuses, the text is selected for you to copy by hand. *Share* (the phone's share sheet) is offered only where the browser has it, which is on a secure page. A token's *Copy* button is on the secure address only.

Nothing is cached on the phone and the page does not work without the box: if the box is unreachable, the browser says so as it always did. Other features that need a secure page (keeping the screen awake, notifications) are not used by the page yet.

On a device that is not an Admin, the Remote access page says that it is for the Admin and shows nothing else; the box refuses its calls as well.

**Safari and the map.** Safari runs the sky map and the other heavy pages much faster on a secure address than on a plain `http://` one (Apple turns the fast code path off for plain pages). Once remote access is on, the page shows **Open the secure address** as a large button, with the copy link and the QR code beneath it; open it on the phone, then use Share, *Add to Home Screen*, so the icon opens the secure address. A page opened on a plain address shows a short hint with the same button and *Not now* (shown once per session). On the secure address the page says *You are on the secure address.* When Tailscale's HTTPS is not yet on, *Turn on HTTPS in Tailscale* opens the DNS page of your account, where you consent once.

## What the page shows, top to bottom

1. **Remote access** (status): connected or not, the one next step, and once it is on, the remote address with *Copy link*, *Share* (where the browser has a share sheet) and its QR code. A Tailscale key that ends within 14 days is a red warning here; further off it is a calm note under *Details*.
2. **Invite a friend**: three steps, a button to Tailscale's Machines page, and *Copy invitation*.
3. **Who gets in without a password**: the list of Tailscale logins, each with a role (*Device* by default; *Admin* shows a warning, because it lets the person change the password and remove devices). *What the roles mean* opens the explanation.
4. **Details** (closed): the name on your Tailscale network, its addresses, the account that signed the box in, the key expiry, *Turn off remote access* and *Sign out of Tailscale*.

## Letting a friend control your telescope

Do not add a friend to your tailnet: they would see all your devices. **Share the machine** instead; they see only the box.

**SkyCtl sends no email or message.** Adding a Tailscale login to the list on the page only says who may come in. You send your friend the sharing link and the address yourself. Next to the remote address, *Copy link* copies it, *Share* hands it to the phone's share sheet, and *Copy invitation* copies a short message with the address and your friend's steps (it has no password and no code in it).

1. In the Tailscale admin console, open the Machines page, choose the box and use *Share*. It makes a link.
2. Send the link to your friend. They accept it in their own Tailscale account (they need one, free).
3. Your friend opens the box's address (`https://<box>.<your-tailnet>.ts.net`, shown on the page and in its QR code) on a device where Tailscale is running.
4. They sign in with the SkyCtl password, or with a code you make for them in Settings, Security, *Add a device*. If you added their Tailscale login to the list on the page, they are let in at once, with the role you chose. Give a friend **Device** unless you want them to be able to change the security settings.

Tailscale's own explanation of sharing: <https://tailscale.com/kb/1084/sharing>. Tailscale's access rules decide which devices can reach the box: tag the box (`tag:skyctl`) and allow only your own devices to reach it. A share is a separate thing, and you can end it at any time in the admin console.

## If the install does not work

When the box has no internet, the system is not one SkyCtl knows, or the package manager refuses, the answer carries the commands to copy and run yourself in a terminal on the box:

```sh
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale up --operator=skyctl
```

The second line signs the box in (it prints a link to open) and, in the same command, lets SkyCtl (which runs as the account `skyctl`) run `serve` and `logout` without root. Do not run a plain `tailscale login` on a box that is signed in: it signs the box out of your tailnet, and a new sign-in forgets that permission. If SkyCtl runs as another account (`skyctl-user`), put that account's name there.

## Two doors, and a password first

The box listens on a second port that only the box itself can reach (`127.0.0.1:8081`); `tailscale serve` hands your tailnet's secure address to it. While the box has no password that port answers *remote access is off until this box has a password* to everything. Every request over the tailnet needs a signed-in session, a token, or a Tailscale login you have allowed. SkyCtl never turns on Tailscale's Funnel.

## Letting a Tailscale login in

An Admin can list Tailscale logins and give each one a role, **Device** or **Admin** (Settings, Remote access has the list, and offers the login that signed the box in as Admin; scripts use `PUT /api/remote/identities`, see the API reference). Every change to the list (adding a login, changing a role, taking one off) is saved the moment you make it, and the page says *The list is saved*; if the box refuses, the page shows why, keeps the row, and offers *Try saving again*. A phone signed in to your tailnet as that login then opens the box without typing the password. A login that is not on the list gets nothing: it sees the sign-in page like anyone else, and so does a device that carries tags (it has no person). Roles are the ones above.

Good to know:

- The list is only ever set by an Admin and the box never adds a login by itself.
- Changing a role, or taking a login off the list, signs it out within a second.
- A **password reset** (the code, or the card's `skyctl-reset` file) empties the list along with every session and token, and stops `tailscale serve`, so no remote way in survives with the old grants. Neither reset runs `tailscale down`: an SSH session that came over the tailnet keeps working.
- For scripts, use a token: a login on the list is for people's browsers, which also check that a page that changes something is the box's own.
- To keep strangers out of your tailnet's view of the box, use Tailscale's own access rules (tag the box and allow only your devices) and **share** the machine with a friend rather than adding them to your tailnet.

## Safety rules the box keeps

- Sign in is only offered, and only done, while Tailscale says the box is signed out (`NeedsLogin`): a second press, a second browser tab or a script cannot sign a signed-in box out. The page then says *signing in is only possible while this box is signed out of Tailscale*, and nothing is changed.
- `install` and `login` are refused while a recording runs. The other actions do not touch the camera or the mount.
- Only an **Admin** may use these actions; each is recorded in the security log.
- **Funnel** is never called. If you (or someone with access to the box) turned it on, the answer carries a warning and the Remote access page shows it.
- Tailscale's own access rules decide who in your tailnet can reach the box. A good setup: tag the box (`tag:skyctl`), allow only your own devices to reach it, and **share the machine** with a friend instead of adding them to your tailnet.

## After a reboot (unverified)

`tailscale serve --bg` is meant to keep its setting, but this has not been checked on a real box. As a precaution SkyCtl notes that you turned serving on and, when it starts, applies it again if Tailscale no longer has it. If the secure address does not answer after a reboot, open Settings, Remote access and tap **Turn on remote access** again, and tell us.

## Safari and the secure address

Safari, and every browser on an iPhone or iPad, runs a page opened over plain `http://` on your own network without its fast JavaScript engine, so the sky map is slower there. Opening the page through Tailscale's `https://` address (above) fixes it, and the map's slow mode keeps it usable over http. Being sent from the http page to an https address does not help: open the https address yourself (type it, or add it to the Home Screen from there). A planned **Secure address** (an https name that works on your home network and on the box's hotspot with nothing to install, [ADR 0085](../adr/0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md)) is designed but not built.

## For scripts and agents

`POST /api/remote/tailscale/{install|login|serve|unserve|logout}` (tag `security`, role Admin): see the [API reference](../reference/api.md).
