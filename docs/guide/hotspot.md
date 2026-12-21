# Field networking

## In the app: Settings, Wi-Fi

Open the gear in the header, then **Wi-Fi** (or **More**, the **Setup** group, **Wi-Fi**, then *Open the Wi-Fi settings*). It is for the Admin: with a password set, sign in first. It needs the Wi-Fi helper that the package installs; on a box without it the page says *Not available here* and changes nothing.

- **What the Wi-Fi does**: *Join a network*, *Hotspot only*, *Both at once* (a Raspberry Pi only, on its one built-in radio; greyed with its reason elsewhere) or *Off*.
- **Network connection**: type the network's name or *Scan for networks* and pick one, give its password (write-only: the box saves it and never shows it again) and, if its name does not work (a phone's Personal Hotspot), choose a **Fixed** address with its gateway and DNS servers.
- **Hotspot**: its name, its password (*Show the password* asks the box, shows it with a QR code that joins it, and is recorded in the audit log; *New password* makes another), *When it starts* (only when you turn it on, at start-up, or when no known Wi-Fi is found), and *Turn on for* 30 minutes, 1 hour, 4 hours or until you turn it off, with the countdown, *Add 30 minutes* and *Turn off now*. A phone on the hotspot reaches only the box: it keeps using mobile data for the internet and may say *No Internet Connection*; that is expected.
- **Network status**: what the box has right now, read from the machine (Admin only): each connection that is up (cable, Wi-Fi, hotspot, a USB link to a computer) with its speed and, for a Wi-Fi radio, whether it joined a network or serves the hotspot, on which band and channel and with what signal; every address with a copy icon beside it; where the Internet goes out (*Internet goes out through eth0 via ...*); the DNS servers; and, in a section of its own that stays closed until opened, the routes. It is closed on a phone and open on a wide screen, and it asks the box every 10 seconds only while it is open. A box that cannot read its network says why and shows nothing else. MAC addresses are never shown. If the page is open over plain `http://`, the browser may refuse the copy: the address is then selected and the page says so.
- **Advanced**: the **country** (the hotspot stays greyed until it is set), the time to press Keep (2, 5 or 10 minutes), the rescue hotspot and *Unblock the radio*.

Every change is a draft until **Apply**. Apply first says what will change and **where to find the box afterwards** (for example *Join SkyCtl-Aleph1 and open http://10.42.0.1*), then *Apply and keep for 5 minutes*. A banner on the page and a message in the status bar count down: press **Keep** to make the change permanent, or **Go back now**. If nobody presses Keep in time, or the box restarts first, it goes back to the Wi-Fi settings that worked by itself, so a mistake cannot lock you out. While a trial waits, every other Wi-Fi change is greyed. During a recording every change is greyed too (a network change could cut the page's own path); only Keep, Go back, *Turn off now* and *Add 30 minutes* still work.

!!! note "Status"
    The page is tested on the Wi-Fi simulator and in a desktop browser. It has not been tried on a real Pi and a real phone yet.

## The older command, `skyctl-hotspot`

It stays in the package for now and is removed in the release that ships the page above. Out in a field there may be no Wi-Fi. `skyctl-hotspot` turns the Pi into a Wi-Fi hotspot that your phone joins directly.

**With one Wi-Fi radio** (the Pi's built-in one): while the hotspot is on, the Pi is *not* on your home network (and an ssh session over Wi-Fi ends). That is why `up` needs `--yes` and switches back by itself after a time limit unless you ask it to stay.

**With two radios** (the built-in one plus a USB Wi-Fi dongle) the hotspot uses the spare radio and the Pi stays on your home network at the same time, so there is no switching, no time limit and ssh keeps working. `skyctl-hotspot` picks the radio that is not connected (or use `--iface wlan1`); `status` shows what it found.

!!! note "Status"
    The one-radio hotspot is tested on a Pi. The two-radio path has not yet been tried with a real dongle.

## Set up once, at home, on the Pi

```
sudo skyctl-hotspot create --ssid SkyCtl --password 'a long password'   # password >= 8 characters; omit it to get a random one
```

A hotspot you made before the program was renamed (up to 0.26 the program found it by itself) is profile `RustFlare-hotspot`: to keep using it and its network name (your phone has it saved), give its name each time, `sudo SKYCTL_HOTSPOT_PROFILE=RustFlare-hotspot skyctl-hotspot up --yes`, or run `create` again with the same `--ssid`. <!-- rustflare-legacy --> A new hotspot is called `SkyCtl-<name of the Pi>` unless you give `--ssid`.

This only defines the profile (WPA2, `10.42.0.1` for the Pi, addresses for phones from NetworkManager's built-in DHCP). Nothing is switched on.

## Use it

```
sudo skyctl-hotspot up --yes                 # on for 30 minutes, then back to the previous Wi-Fi automatically
sudo skyctl-hotspot up --yes --minutes 240   # longer
sudo skyctl-hotspot up --yes --keep          # stays on until you say otherwise
sudo skyctl-hotspot down                     # off now, back to the previous Wi-Fi
sudo skyctl-hotspot status
```

On the iPhone: Settings > Wi-Fi > join *SkyCtl*, then open `http://10.42.0.1` (or `http://10.42.0.1:8080`). `http://<pi-name>.local` usually works too.

With `--keep` there is nothing to bring the Pi back to your home network except `down` or a reboot (the profile never auto-connects), so run it from the phone's ssh app or keep the default time limit while you are testing.

## Safety

- `up` refuses without `--yes`, and `--dry-run` shows every command first.
- The automatic way back is scheduled before the switch, so a failure while switching cannot strand the Pi.
- The previous network is remembered, and the profile never auto-connects: after a reboot the Pi returns to its normal Wi-Fi.

## Limits

- 2.4 GHz only (`band bg`) for range; no internet for the phone through the hotspot.
- Needs NetworkManager (Raspberry Pi OS Bookworm and newer) with `dnsmasq-base` (installed by default).
