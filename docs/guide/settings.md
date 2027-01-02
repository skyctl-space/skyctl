# Settings

*In the [Windows](windows.md#features) and [macOS](macos.md#features) apps some of this is not supported (Wi-Fi, computer name, clock and time zone, power off and battery stop, remote access).*

The **gear** at the top right of every screen opens Settings: the things that belong to the computer (the computer and what it is attached to) rather than to one imaging session. The things you set for a session (optical setup, stacking, plate solving, eclipse, sequences) stay in the [More tab](more.md).

- On a **phone** Settings is a full-screen sheet in two levels: the list of sections first, then one section's page with a back arrow at the top left. The **X** closes it from anywhere.
- On a **tablet or a computer** it is a dialog with the list of sections at its left and the page at its right, as tall as the window allows (up to 820 px). It always opens on the first section (**Computer**); a link such as `#settings/storage` opens the section it names.
- The browser's **Back** button closes it (on a phone, from a page it goes to the list first), and **Escape** closes it. The address has a hash, `#settings` or `#settings/storage`, so a link or a bookmark opens a section directly.
- The live picture keeps running behind it, and a recording keeps running: **the gear always opens, also while recording**. A control that would disturb a recording (choosing another drive, the RAM buffer) is greyed with its reason written under it, and a small padlock in the list marks a section that has such controls. A red bar at the top of Settings shows the recording and has a **Stop** (it asks once).
- **Hide controls** hides the header and so the gear. Settings can still open from a message in the status bar (a drive notice, for example) and closes back to the full-screen picture.

| Section | What it holds |
| --- | --- |
| [Name and mode](#box) | The computer's name and mode, how to reach it, its time zone, its number, and the first-run setup. |
| [Security](#security) | The password, the devices that have access, Add a device (a code or a QR code), tokens for scripts and the security log. |
| [Wi-Fi](#wi-fi) | The network the computer joins, its own hotspot, the country, and the Keep or Go back window that undoes a change by itself. |
| [Remote access](#remote-access) | Reaching the computer from away with Tailscale: install, sign in, the secure address, who comes in, sharing it with a friend. |
| [Alerts](#alerts) | An alert on your phone (through the free ntfy app) when a run needs you: one at once and one more after 10 minutes, nothing after that. |
| [Secure address](#secure-address) | A trusted https name for the computer on your own network: it makes Safari on an iPhone or iPad fast and encrypts the password. |
| [Language](#language) | The language of the page, on this phone. |
| [Display](#display) | The size of the controls on this device: Automatic, Gloves, Standard or Compact. |
| [Site and clock](#site-and-clock) | Your latitude and longitude, and whether the clock is synchronised. |
| [Sky](#sky) | The star density of the map, slow mode for Safari on plain http, and the credits of the sky data. |
| [Storage](#storage) | Where recordings go, free space; the drive list opens the same *Use for captures…* sheet as Files. |
| [Power](#power) | The supply (a Pi's voltage, a battery, keeping the computer awake) and, where the computer declares them, the [12 V ports](power-outputs.md). Absent where there is nothing to show. |
| [Computer](#computer) | What the computer is, whether its USB 3 and Wi-Fi work, the Wi-Fi antenna of a computer that has the choice, the temperature, where recordings go, the versions, Restart and Shut down. On every computer. |
| Updates | The version you run, a newer one and what it changes, Install, Go back, Stay on this version (pin), and your notes on each version: see [Updating](updating.md). |
| [Advanced](#advanced) | The RAM buffer and what happens at startup. |
| [Help and records](#help-and-records) | Send diagnostics, the session log, folder names, the version and acknowledgements, and tips for this phone. |

The sections are listed in three groups: **Access** (Name and mode to Display), **Place and computer** (Site and clock to Advanced) and **Help**.

## Name and mode

<a id="box"></a>

Everything the [first-run setup](first-run.md) asked, and a little more.

- **Name**: the name shows on every phone and in the header. Type a new one (1 to 40 characters) and press *Save*; *Discard what you typed* puts the old one back. Renaming works during a recording.
- **Mode**: *Solar and planetary* (the default) or *Deep sky* (Beta). The first switch to Deep sky asks once (tested on simulators only, stay near the telescope on your first nights) and the computer remembers your answer. A change of mode is refused while a recording runs.
- **How to reach this computer**: by name (`http://<name>.local/`), by address, and the computer number. If the name does not open on a phone (some Android phones and some networks do not resolve `.local`), use the address. *Network name* changes the name phones find the computer at; the page then reloads at the new name. It is greyed while a recording runs, with its reason.
- **Time zone and clock**: the zone the computer names its files in and whether the clock is synchronised to a time server. When this phone is in another zone, *Use this phone's time zone* sets the computer's (greyed while a recording runs); when the clock is not synchronised and differs from the phone's by more than 2 seconds, *Set it from this phone* sets it. The wording says how far off it is in days, hours, minutes or seconds. It works with no internet (a box on its own hotspot, with no clock battery, starts at a wrong date): the box switches automatic time off for a moment, sets the time and switches it on again, so it goes back to a time server by itself once it has a network.
- **This computer**: the computer number (the same on every phone, it never changes) and the version.
- **First-run setup**: *Finish setup* while the setup is not done (it continues at the step the computer kept); *Run setup again* on a computer that is done (nothing is erased).

## Security

The page starts with where the computer stands (**No password**, with the form to set one, or **Protected**). Then: see which devices have access (this one first) and sign one or every other one out, add a phone with a six-digit code or a QR code, change the password and make tokens for scripts (each behind its own button), and read the security log (folded, with the roles and the reset help). There are two roles: an **Admin** (the password) and a **Device** (an added phone or a token), and only an Admin can change anything here; a device sees the controls greyed, with the reason said once at the top. While the computer has no password a chip on the picture, the dot on the gear and a status-bar advice say so. Everything is explained in [Passwords, devices and who can do what](passwords-and-devices.md).

## Wi-Fi

The network the computer joins and its own hotspot, for the Admin. A change is a draft until *Apply*; the computer then waits for *Keep* (a banner and a status-bar message count down) and goes back by itself if nobody presses it. Everything is greyed with its reason during a recording. The whole page, step by step, is in [Field networking](hotspot.md).

## Alerts

For the Admin. When a run needs you (it waits for you to press Resume, the computer would not go back to the plan by itself, a meridian flip asks what to do, the plan run stopped because of a problem, or the mount stopped answering for a minute during a run), the computer can send **one alert to your phone at once and one more after 10 minutes** if nobody has read it on the computer. Then nothing more. It is off until you turn it on.

1. Install the free **ntfy** app (App Store or Google Play).
2. In Settings, **Alerts**, turn on *Send alerts to my phone*. In the app add a subscription: scan the code on the page, or paste the **topic name**. The computer made the topic name at random and it is the secret: anyone who knows it can read your alerts. *Make a new topic name* replaces it (and you subscribe again).
3. Press **Send a test alert**. It should arrive within a few seconds.

Under *Server and access token* you can use your own ntfy server instead of the public ntfy.sh, and give an access token if that server is protected (the computer keeps it and never shows it again). An alert leaves the computer and goes to that server, then to your phone. It names this computer and says what happened; it has no place, serial number, network name or target name, and it may show on a locked screen. It needs the computer to have internet: if the send fails, it tries three times and then gives up (the run goes on).

!!! note "Status"
    Tested on the simulators and a stand-in server only. Delivery to a real iPhone and Android phone has not been checked yet.

## Remote access

Reach the computer from away (a field, a friend's house, mobile data) through **Tailscale**, a private network of your own devices. The section is listed only on a computer that has it, and it needs a password first (Settings, Security): the page says so and has a button that goes there. The steps are in order and the page shows the next one: **Install Tailscale** (with the commands it runs, and a progress line while it works: it can take up to 15 minutes), **Sign in** (a link, and a QR code for the phone), turn on **HTTPS certificates** in your tailnet's DNS page (the page says that the machine's name then appears in public certificate logs, and suggests a neutral name first), then **Turn on remote access**, which shows the address `https://<computer-name>.<your-tailnet>.ts.net` with a QR code and **Turn off remote access**. A Tailscale key that will expire is flagged with *Disable key expiry in the Tailscale admin console*. A funnel (a way to reach the computer from the whole internet) is never turned on by SkyCtl; one found on is shown as a warning.

Below that, the list of **Tailscale logins** that come in without a password, each as a **Device** or an **Admin** (the login that signed the computer in is offered as Admin), and a short text on **sharing the machine with a friend** instead of adding them to your tailnet. *Install* and *Sign in* are greyed with their reason while a recording runs (they change the network). The whole story, with the friend's steps, is in [Remote access with Tailscale](remote-access.md).

## Secure address

**Settings, Secure address** gives the computer a real `https://` name under `skyctl.link` that your phone trusts, with no app and no account. Safari on an iPhone or iPad runs the page about 20 times slower over plain `http://` (measured), so on those devices the status bar offers it. On other browsers it is only here, quietly.

The page says where it stands (off, registering, ordering the certificate, ready, or the trouble with its reason and that the computer tries again by itself), shows the address as text with a *Copy* button and a QR code, and checks from this device whether the address can be reached. **Open it yourself**: the plain page never redirects, because that does not make Safari fast; scan the QR code, type the name or tap *Open the secure address*, then add it to the Home Screen. Sign in again there: it is a different address, so the sign-in here does not carry over. The page also gives the day the certificate ends and the day the computer asks for a new one (it needs the internet about once a month; without it the secure address stops opening and the plain address keeps working).

*More* explains why a name is needed: browsers trust only `https` names, the certificate comes from Let's Encrypt and its private key never leaves the computer, the name points to the computer's private address on your network, and the name and that address are visible in public DNS (the project's service holds no data of yours). *Forget this address* asks first, asks the service to remove the name and deletes the key and certificate; turning it on again makes a new name. Under *Advanced* a switch uses Let's Encrypt's test certificates, which no browser trusts: for diagnosis only. The gear's dot is never raised by this section. It needs an Admin.

!!! note "Tested on simulators only"
    The page was tested against stand-ins for the computer's routes. Not yet run with a real certificate in a real browser, nor on an iPhone.

## Language

The language of the page: **Automatic** (the language of the browser on this device, English when it is not one we have), **English**, **Español** or **Français**. The choice is kept in the browser of this device, not on the Pi, so a phone and a laptop on the same Pi can use different languages. The page changes at once.

Words about the sky and the camera (*stack*, *flat*, *dark*, *gain*, *seeing*...) stay in English in every language, in italics where the language has no word of its own of the same kind. A text that has not been translated yet shows in English. The Pi's logs, the files' notes, the session log and the API stay in English in every language. How the translations are made, and how to help: [Translating the interface](../project/translating.md).

It is its own section because it is the one setting here that belongs to **this phone**, not to the computer. The page says so first.

## Display

The size of the controls (buttons, text, rows and bars) **on this device**: **Automatic**, **Gloves**, **Standard** or **Compact**. The picture, the sky map, the STOP buttons and the slew pad keep their size in every choice.

- **Gloves** is the size SkyCtl always had: large controls, easy to press with gloves.
- **Standard** draws controls as a phone app does. Each one still has a target of at least 44 px on a touch screen.
- **Compact** is smaller controls and text, for a computer with a mouse.
- **Automatic** (the choice of a new device) is Standard on a touch screen (a phone, an iPad, the phone apps) and Compact with a mouse (and in the desktop app). It never picks Gloves.

Like the language, the choice is kept on this device only, so a gloved phone and a laptop can look at the same computer at different sizes. The whole page changes as soon as you pick one. The same choice sets the density of the deep-sky screen (Gloves, Standard and Compact are its gloves, touch and fine). The setup offers it as its first step. **After an update from a version without this setting, every device starts on Automatic**: a laptop that was drawn large now shows Compact, a phone Standard. Pick *Gloves* to get the old size back.

## Site and clock

Type your latitude and longitude in degrees, east positive (a site west of Greenwich has a negative longitude), and save. It stays on the Pi and is used by **Go to Sun**. The section also shows whether the Pi's clock is synchronised to a time server, which Go to Sun needs.

**Magnetic declination.** Once the site is saved, a line says how far true north is from a compass needle here (for example "true north is 1.2° east of the needle"), from the World Magnetic Model computed on the computer for your site and the date; nothing is sent out. It is for a first rough polar alignment with a hand compass, and it never moves anything. The same line is in the [polar alignment](polar-alignment.md) list before a run.

**Sky darkness.** Under the place: how dark the sky is at this site on a clear, moonless night, as **Not set** (the default: Tonight ranks as it always did), **City** (few stars, the Milky Way never shows, SQM about 18), **Suburb** (the Milky Way faint overhead, about 19.5), **Rural** (the Milky Way clear, light domes on the horizon, about 21) or **Dark** (the Milky Way casts detail, over 21.5). If you have a sky quality meter, type its reading (15 to 23) under the cards: it replaces the level. Deep sky's Targets uses it to rank faint galaxies and nebulae lower under a bright sky (the list says *ranked for a suburb sky*, and a row the sky pushed down says *faint, suburb*); planets and the Moon are not judged, and the Sun, Moon and planet profiles are untouched. It is a setting of the computer, kept with the site, and the first-time setup asks it once after the site (you can leave it as it is).

**Horizon.** Under the place, the horizon is shown as a picture: what you see from the telescope, all around from north to north. **Edit the horizon** (iPad or laptop) opens it: drag a point up to the top of a tree or a roof, tap the line to add one, name a stretch (*trees*, *roof*) so that messages can say it, or **Put it where the telescope points** (aim with the pad first; the page never moves the mount). Tonight's targets are drawn on it, dashed where the ground hides them. **List** shows the points as a table; **Import a file** reads "azimuth altitude" lines; the menu exports them or removes all. At most 72 points; one horizon per computer. **Save the horizon** keeps it.

*Use this device's location* works only on a secure page (browsers share a location only with HTTPS), so on the plain `http://` address the button is not offered and a line says so (in the window of the Mac app it is greyed: that window is never given the location): type the latitude and longitude (see [Phone setup](phone-setup.md)). On the [Secure address](secure-address.md) and on the [Tailscale address](remote-access.md) the button is there.

## Sky

The star density of the map, **Slow mode** (for Safari on a plain `http://` address) and the credits of the sky data. See [The sky](sky.md#star-density).

## Storage

The drive is remembered by its **filesystem UUID**, not by the name it was mounted under. Desktop auto-mounting names a drive after its label and appends a number when a stale mount point is left (`ASTRODRIVE`, then `ASTRODRIVE1`); SkyCtl finds the drive again wherever it is mounted, and settings saved by older versions follow a renamed mount by themselves when exactly one mount fits.

Pick the drive for captures under **Save to** (a USB stick appears automatically) and press *Use*; the choice is remembered. It shows how much is *Used*, the free space and the recording time left at the current frame rate. **Internal storage (SD card)** is in the same list, and when another place is in use (or the drive was pulled out) a button **Use the SD card** (or **Use the internal storage**) chooses it in one tap, with a **Keep this much free (GB)** reserve (see [Record](record.md#recording-to-the-pis-own-sd-card)). A computer with another partition of its own disk (a small system partition and a big `/home`, for example) lists it too as **Internal disk /home**: the entry points at a `skyctl` folder in the home of the account the recorder runs as when that home is on the partition, so it works without a command; where the folder cannot be made (a place that belongs to root) the entry is greyed and shows the one command that makes it. Any other folder of the computer can be typed under **Or a folder on this computer** (it must be one the SkyCtl service may write to); a folder on the computer's own disk that is deleted or moved while SkyCtl runs is made again, empty, with a message, and a recording that was writing into it stops; a folder on a drive that cannot be made again says it *does not exist*, until you make it or choose another; the line under the bar says how much the folder holds now, counted at most once a minute. A folder on the system's own filesystem keeps the same reserve as the internal storage. The switch *Write recordings directly to the drive* uses direct writes (`O_DIRECT`) instead of the page cache; it is for comparing speeds and is refused if the drive does not allow it.

- A removed drive is never silently replaced by the SD card: recording refuses to start until it is back.
- FAT32 sticks work, but a file cannot exceed 4 GB, so long recordings continue in `_part2`, `_part3` files.
- **On SkyCtl OS** (and Nightbase) a card or a stick is mounted by the computer itself when you plug it in, under `/media/astro/<label>` (a second drive with the same label gets a number), and appears in this list within a few seconds. FAT32, exFAT, NTFS and ext4 are mounted; a drive the system says is not clean is mounted read-only, with the reason shown, so you can copy the files off. The internal disk and the data partition are never offered as a card. Eject works as above; the computer does not power a port off, so the message says *Unmounted: safe to remove the drive*.
- Use a USB 3 (blue) port for the stick and a different blue port for a USB 3 camera, so they do not share a controller.
- **Eject** moved to the drive's card in Files > Places (**Eject…**): it flushes and unmounts the stick (and powers it off) before you pull it, and the card then says *Safe to unplug*.

## Power

Two parts. **Supply** is shown where the machine has something to show: a **Raspberry Pi** (its supply), a **computer with a battery**, or one that **can sleep**. **12 V outputs** is shown where the computer declares switched 12 V ports ([names, uses and power-on](power-outputs.md)). A machine with neither, a server or a virtual machine, has no Power section. (Before 2026-12-29 these were two sections, *Power outputs* and *Power and computer*; an old link to either opens this one.)

- **A Raspberry Pi's supply.** The input voltage (a Pi 5 reports it; the official supply gives about 5.1 to 5.25 V) and whether the Pi is **under-voltage now** or has been since it booted. A Pi 5 also says its **USB current limit**: *default* (600 mA for all ports together, until the Pi knows the supply gives 5 A) or *lifted* (`usb_max_current_enable=1`, 1.6 A); lifting it is only safe with a verified 5 V / 5 A supply, see [Troubleshooting](troubleshooting.md#raspberry-pi-5-the-usb-current-limit). An under-voltage is said once per episode (a notice and a chip on the picture, *Under-voltage 4.50 V*), counted, and written to the event log and to every recording's note, so a damaged recording can be explained. The usual causes are a weak supply or cable, and a camera and a drive drawing from the same supply (a powered USB hub helps). By default it only warns; you can ask for a recording to be **stopped and saved after 10 or 60 seconds** of continuous under-voltage, though that does not make a weak supply safer.
- **A battery** (a laptop, some UPS boards). The percentage, whether it is charging, and the time left. It is warned about at 15% and 10% while discharging. **Stop and save a recording when the battery is nearly empty** (on by default where there is a battery): at 5, 10 or 15% **while it is discharging** (never on the mains, and not on a single noisy reading: three in a row), the recording is stopped and flushed to the drive so the file is not lost. *Then power the computer off* (off by default) does so 20 seconds later and is cancelled if the power comes back. A camera's own voltage is not shown: no camera driver reports one.
- **Keep the computer awake** (only on a machine that can sleep or has a lid): *While recording or tracking* (the default: held only while a recording, tracking or guiding is busy, so it costs nothing the rest of the time), *Always while running*, or *Never*. It stops the computer sleeping, or closing the lid putting it to sleep, in the middle of a recording. It does not stop the power button, a battery that runs flat, or a desktop that darkens its own screen. A chip, *Kept awake*, shows while it is held. A Pi cannot sleep, so it does not show the choice.

## Computer

The same section on every computer, an ASIAIR running SkyCtl OS and a Raspberry Pi included. Reading it is always possible; Restart and Shut down are greyed, with their reason written under them, while a recording, a run, a meridian flip, a move of the mount or guiding goes on, and where the system does not give SkyCtl the permission.

- **What it is.** The model and the memory. While the computer's own description says it was **not checked on a real unit**, one line says so; it goes away by itself when that changes.
- **Connections** (only on a computer whose description lists them). **USB 3 ports**: *Working*, or *Not working* with the reason (the controller's firmware file is missing: install SkyCtl OS again with your backup in SkyCtl Imager). **Wi-Fi radio**: *Working*, or *Not working* when the radio is not there (the computer can neither scan nor make its hotspot). **Bluetooth**: on or off, read only.
- **Wi-Fi antenna** (a computer that has the choice, such as the ASIAIR Plus): *Inside the case* or *External socket*. The default is **External socket**, ZWO's own setting; with nothing screwed on the socket, Wi-Fi is weak or finds nothing, so choose *Inside the case*. It takes effect after a restart, and the page says so until then. A Raspberry Pi has only its own antenna: the choice is shown greyed, with that reason. If a Wi-Fi scan finds nothing on a computer with the choice, the Wi-Fi section says so and points here.
- **Temperature.** The processor's temperature, and whether it has been slowed down to cool off. While recording, a slowdown is also said once in the status bar; nothing is added to the picture.
- **Recordings.** Where they are saved and how much room is left, with a button to the Storage section.
- **System.** SkyCtl OS's and Nightbase's versions (SkyCtl OS only), Debian and the kernel, and how long the computer has been running. SkyCtl's own version is not repeated here: the link **SkyCtl: see Updates** opens Settings > Updates.

In the list, Computer's line is its state, for example *ZWO ASIAIR Plus · 53 °C* (the model alone, or the temperature alone, when the other is unknown).
- **Restart** and **Shut down** each ask first. **Shut down** shows a switch, **Switch the 12 V ports off first**, on by default: every port that is on is switched off, one by one, before the computer powers off, so a dew heater does not drain a battery all night. A port that will not switch off stops the shut down. With a camera's cooler on, **Shut down** also shows **Warm up the camera first**, on by default, and its button reads **Warm up and shut down**: the cooler's target rises 1 °C at a time over the length remembered for that camera, the cooler is switched off, the ports go off, and only then the computer powers off. While it waits, this page shows the steps and **Cancel the shutdown** (which also cancels the warm-up and leaves the cooler at the target it reached); every page says it in the status bar. If the camera stops answering, SkyCtl says so and shuts down anyway, because you asked for it. Switch the warm-up off to shut down at once. Restart has no such switch: the ports go off while the computer restarts and come back only as set in *Power*, *At power-on*. (Whether a port stays on after a shut down is not known yet, to be measured on a real unit.)

Tested on simulators only; not run on an ASIAIR.

## Advanced

Defaults that rarely need a change, in one row; its line reads the state (*RAM buffer 1024 MB · reconnects at startup*). A change applies when you press its button or leave the field.

### RAM buffer

The size of the RAM buffer that recordings pass through (default 1 GB, at most 70 % of the free memory), how many frames it holds at the current frame size, and whether the stacker is connected. It cannot be changed while a recording runs.

### Startup

*Reconnect camera and mount at startup* (on by default): the service reopens the last camera and mount after a restart. Mount tracking is never switched on automatically.

Guiding settings (how strongly the guider corrects) are on the [Track](track.md) tab, under *Guiding settings*.

## Help and records

One page with five blocks: **Send diagnostics** (see [Sending us what we need](sending-diagnostics.md)), the **Session log**, **Folder names**, **Version and acknowledgements**, and **On this phone**, which keeps the tip about the phone's Auto-Lock (set it to Never for the session, and use Share, Add to Home Screen for a full-screen app). The **?** in the header opens the guides and the glossary.

### Session log

An opt-in log of what the tracker and guider saw, plus small frames. Useful when reporting a problem. It writes into a `logs` folder on the capture drive and stops at 200 MB. Every guide pulse in it says whether frames were being recorded at that moment (`capturing`) and in which burst. Nothing identifying is logged. A log you switched on stays on across a restart or a reboot (a new file each time); switching it off, ejecting the drive, a failed write or the 200 MB limit switch it off for good.

### Folder names

**Folder names** lists the short tags that go into folder and file names, one per camera and one per optical setup: a recording of Saturn with the ASI533MC Pro on the setup "C11 + Barlow 2x" goes to `saturn_ASI533MC-Pro_C11-Barlow-2x`. The app makes a tag the first time it sees a name (the camera's name without the maker, the setup's name as a short slug) and keeps it. Type another and press Save or Enter: letters, digits and dashes, up to 24, and not one that another camera or setup uses. A rename applies to new folders and files only; the ones already on the drive keep their names.

### Version and acknowledgements

The installed version is shown at the right of the status bar at the bottom of every screen; pressing it opens **Settings > Updates**, which looks for a newer version once a day (it never installs by itself), installs one when you say so, goes back to an older one and can pin the version. See [Updating](updating.md); this is not yet tried on a real Pi.

The block **Version and acknowledgements** shows the version and the **acknowledgements**. Today there are two: *ToupTek SDK (libtoupcam), version 60.33015.20261024, (c) ToupTek, used to drive ToupTek and compatible cameras.* ToupTek's library ships in its own package, `skyctl-driver-toupcam`, which also says the version it holds (so the version shown follows that package, not the program); ToupTek asked for this acknowledgement and for the version, and the version shown is the one of the library actually loaded (the packaged one before it is loaded). The licences and notices of the libraries are in `/usr/share/doc/skyctl/` and, for each maker, in `/usr/share/doc/skyctl-driver-<maker>/` on the computer. The second is *QHY SDK (libqhyccd), version 26.07.28, (c) QHYCCD, used to drive QHY cameras (not yet tried on a real QHY camera).* QHY's SDK has no licence text; its library and firmware ship in the package anyway ([Hardware](../reference/hardware.md#qhy-cameras)), and the same line names the version of the library actually loaded.
