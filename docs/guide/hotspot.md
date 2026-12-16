# Field networking

Out in a field there may be no Wi-Fi. `skyctl-hotspot` turns the Pi into a Wi-Fi hotspot that your phone joins directly.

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
