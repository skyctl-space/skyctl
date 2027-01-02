# Field networking

*Linux only: the [Windows](windows.md#features) and [macOS](macos.md#features) apps do not manage Wi-Fi or a hotspot.*

## In the app: Settings, Wi-Fi

Open the gear in the header, then **Wi-Fi** (or **More**, the **Setup** group, **Wi-Fi**, then *Open the Wi-Fi settings*). It is for the Admin: with a password set, sign in first. It needs the Wi-Fi helper that the package installs; on a computer without it the page says *Not available here* and changes nothing.

- **What the Wi-Fi does**: *Join a network*, *Hotspot only*, *Both at once* (a Raspberry Pi only, on its one built-in radio; greyed with its reason elsewhere) or *Off*.
- **Network connection**: the computer knows **one** network and its hotspot, nothing else: choosing another network here replaces the current one (it is not added to a list, and there is no *Forget*), so it is never unpredictable where the computer attaches. Type the network's name or *Scan for networks* and pick one, give its password (write-only: the computer saves it and never shows it again) and, if its name does not work (a phone's Personal Hotspot), choose a **Fixed** address with its gateway and DNS servers.
- **Hotspot**: its name, its password (*Show the password* asks the computer, shows it with a QR code that joins it, and is recorded in the audit log; *New password* makes another), *When it starts* (only when you turn it on, at start-up, or when no known Wi-Fi is found), and *Turn on for* 30 minutes, 1 hour, 4 hours or until you turn it off, with the countdown, *Add 30 minutes* and *Turn off now*. A phone on the hotspot reaches only the computer: it keeps using mobile data for the internet and may say *No Internet Connection*; that is expected.
- **Network status**: what the computer has right now, read from the machine (Admin only): each connection that is up (cable, Wi-Fi, hotspot, a USB link to a computer) with its speed and, for a Wi-Fi radio, whether it joined a network or serves the hotspot, on which band and channel and with what signal; every address with a copy icon beside it; where the Internet goes out (*Internet goes out through eth0 via ...*); the DNS servers; and, in a section of its own that stays closed until opened, the routes. It is closed on a phone and open on a wide screen, and it asks the computer every 10 seconds only while it is open. A computer that cannot read its network says why and shows nothing else. MAC addresses are never shown. If the page is open over plain `http://`, the browser may refuse the copy: the address is then selected and the page says so.
- **Another SkyCtl computer** (**Beta**): *Join another computer's hotspot*, for two computers that take part in [several telescopes on one page](deep-sky.md#several-telescopes). There is nothing to switch on: every computer offers it.
- **Advanced**: the **country** (the hotspot stays greyed until it is set), the time to press Keep (2, 5 or 10 minutes), the rescue hotspot and *Unblock the radio*.

**Made in SkyCtl Imager.** If you turned the hotspot on in SkyCtl Imager when you wrote SkyCtl OS, the first start takes that name and password as the computer's hotspot: it is on from the first boot (*Hotspot only*, starting at start-up), or, if you also gave a home network in the installer, that network is joined first and the hotspot starts only when no known Wi-Fi is found (*When no known Wi-Fi is found*) and appears here with its name, *Show the password* and *Turn off now* like any hotspot you make yourself. Change the name, the password or *What the Wi-Fi does* here whenever you like; nothing from the installer comes back later: what the installer gave is only a starting point, and anything you change here takes over from it for good. The installer gives one home network only.

Every change is a draft until **Apply**. Apply first says what will change and **where to find the computer afterwards** (for example *Join SkyCtl-Aleph1 and open http://10.42.0.1*), then *Apply and keep for 5 minutes*. A banner on the page and a message in the status bar count down: press **Keep** to make the change permanent, or **Go back now**. If nobody presses Keep in time, or the computer restarts first, it goes back to the Wi-Fi settings that worked by itself, so a mistake cannot lock you out. Going back also brings back a hotspot that was on. If it does not start at once (the radio can be busy, or restart, for a moment), the status bar and the Wi-Fi page say *The hotspot is not back yet* and SkyCtl tries again, about once a minute, until it starts or you turn it off. The same happens to a hotspot that does not start after a restart. While a trial waits, every other Wi-Fi change is greyed. During a recording every change is greyed too (a network change could cut the page's own path); only Keep, Go back, *Turn off now* and *Add 30 minutes* still work.

!!! note "Status"
    The page is tested on the Wi-Fi simulator and in a desktop browser. It has not been tried on a real Pi and a real phone yet.

## The hotspot and your network at once: one channel

On a Raspberry Pi both run on the one radio, so the hotspot is on the same channel as your network. When the network changes channel (the computer
reaches another node of a mesh, or the router picks another one), the computer restarts the hotspot there about half a minute later: phones drop
for a few seconds and join again by themselves, and the computer's own connection may pause for a few seconds too. A network that keeps moving is
followed more slowly.

Where no hotspot is allowed (a 5 GHz radar channel, such as 52 to 144), the computer stays on your network, turns the hotspot off and says so in
the status bar; the hotspot comes back by itself when the network is on an allowed channel. *Turn off now* ends the waiting. If the computer loses
your network for a minute while the hotspot is on, the hotspot steps aside for a minute so that the computer can rejoin, then returns either way.
If you need the hotspot without fail, tick *Lock this network to 2.4 GHz*.

This part has not been tried on a real radio yet.

On the iPhone: Settings > Wi-Fi > join the hotspot by the name set above (the page's own example is *SkyCtl-Aleph1*), then open `http://10.42.0.1` (or `http://10.42.0.1:8080`). `http://<pi-name>.local` usually works too.

## The older command, `skyctl-hotspot`, is gone

Up to release 0.30 the package had a command, `skyctl-hotspot`, for the same purpose. The release after 0.30 removes it: the Settings page above does what it did (the hotspot's name and password, switching it on for a time and back by itself, status) and more. Installing that release over an older version removes the command by itself; nothing else on the computer changes, and a hotspot that was on stays as it is.

- A hotspot profile that the old command made is found by the Settings page, which offers to take it over (its name and password stay, so your phone still knows it).
- Using a second, USB Wi-Fi radio for the hotspot is not supported (the hotspot and a connection to a base station at once work on a Raspberry Pi's built-in radio only).
- The scripts that called `sudo skyctl-hotspot ...` must be changed to use Settings, Wi-Fi.

## Limits

- 2.4 GHz only for range; no internet for the phone through the hotspot.
- Needs NetworkManager (Raspberry Pi OS Bookworm and newer) with `dnsmasq-base` (installed by default).
- The computer answers the phone's name lookups for its own [Secure address](secure-address.md) name only, and only while that is turned on; it never gives the phone a route to the internet.
