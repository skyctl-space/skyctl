# Wi-Fi: a hotspot and a base-station connection at the same time

- Status: design; the owner answered every question on 2026-12-20 (section 12). Nothing built. Decision record: [ADR 0081](../adr/0081-the-box-manages-its-wi-fi-through-a-root-helper-with-confirm-or-revert.md).
- Date: 2026-12-20
- Builds on: [ADR 0056](../adr/0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md) (Settings modal), [ADR 0057](../adr/0057-the-box-never-depends-on-a-connected-client.md) (the box never depends on a client), [ADR 0064](../adr/0064-sessions-and-an-argon2id-password-replace-http-basic.md) to [ADR 0067](../adr/0067-the-audit-log.md) (password, roles, reset, audit), [ADR 0069](../adr/0069-remote-access-is-tailscale-only-through-a-loopback-listener-that-always-authenticates.md) (the root helper pattern), [ADR 0021](../adr/0021-use-profiles.md) (greyed with a reason, never hidden), [Field networking](../guide/hotspot.md) (`skyctl-hotspot` today).

## 1. What the owner asked for

Run the box's own Wi-Fi hotspot (an access point that a phone joins; the owner calls it "ad-hoc") **at the same time** as the box's
connection to a base station (the home router, or a phone's Personal Hotspot), and configure both from the app, with the automatic way back after N minutes that `skyctl-hotspot` has today. He has done it
on a Pi before.

**Scope, the owner's decision of 2026-12-20:**

- **The Wi-Fi control is for any box** (any Linux computer whose Wi-Fi NetworkManager manages): networks, the hotspot on and off, a fixed
  address, the confirm-or-revert timer, the addresses list.
- **The dual mode** (a hotspot and a base-station connection at the same time) **is for the Raspberry Pi only, on its one built-in
  radio**, because that is hardware we know and test. It sits behind a capability check (a Raspberry Pi model read from the device tree,
  and what the built-in radio offers); on any other computer it is greyed with its reason (ADR 0021).
- **No USB Wi-Fi dongle is supported** (the owner's decision of 2026-12-20): nothing is designed, built, tested or promised for a second
  radio. A box that happens to have one sees it listed read-only ("not used by SkyCtl"); SkyCtl never puts a profile on it.

Field evidence that shapes the design (2026-12): on an iPhone Personal Hotspot the iPhone handed out `172.20.10.x/28` addresses and
`<box>.local` did not resolve from the phone. The owner fixed the box's address by hand with `nmcli` (a fixed address inside the phone's
`/28`, the phone as gateway and DNS). A fixed address per saved Wi-Fi network belongs in the same screen.

A word on "ad-hoc": 802.11 ad-hoc (IBSS) is a different mode that phones no longer join; what the owner means, and what this design
builds, is **access point (AP) mode**, which is what `skyctl-hotspot` already uses.

## 2. User stories

1. **At home, laptop on the router, phone in the garden.** The box stays on the home Wi-Fi (updates, Tailscale, the laptop) and also
   serves its own hotspot so the phone at the telescope does not depend on the router's reach.
2. **In a field with only a phone.** The box joins the phone's Personal Hotspot (the phone keeps its internet for weather and
   downloads) and also serves its own hotspot so an iPad can join the box directly. Because `.local` does not resolve on an iPhone
   hotspot, the box keeps a fixed address on that network, which the person chose once ("Always use this address here").
3. **In a field, nothing at all.** No known network is found at start-up: the box starts its hotspot by itself (the rescue hotspot), so
   it can never be lost.
4. **Testing the hotspot on one radio without dual mode** (any box, or a Pi where it is off): the person turns the hotspot on for 30
   minutes; the box goes back to the home Wi-Fi by itself when the time is up (today's `--minutes`), with the countdown on screen,
   *Extend* and *Turn off now*.
5. **Changing something risky** (a fixed address, another network, turning dual mode on): the box applies it, asks
   *Keep these Wi-Fi settings?* and goes back to the last settings that worked if nobody says *Keep* within 5 minutes, also across a
   reboot or a crash of the app.
6. **Finding the box.** Every address the box has (each with the network it is on) is listed in Settings and reachable from the status
   bar, so a person on one path can tell another device where to go.

## Owner's decisions of 2026-12-21

* **Saved networks** (forget a network, set its order) were "not for 1.0" here. **Superseded on 2027-01-02: never.** A box knows one client network and its hotspot, nothing else ([ADR 0103](../adr/0103-a-box-knows-one-client-network-and-its-hotspot-never-a-list.md)).
* The **hotspot on 5 GHz** (a band selector in dual mode) is **not now**.
* **Release 0.31 is planned to ship the Wi-Fi section**, so the old `skyctl-hotspot` command is removed in that release's commit (the files are listed in lane L10 of [plan-1.0.md](plan-1.0.md)).

## 3. What the radios can do (research, with sources)

### 3.1 The radio matrix

| Box | Client (base station) | Hotspot | Both at once | What the design offers |
|---|---|---|---|---|
| Any computer, no Wi-Fi radio | no | no | no | Addresses only; the Wi-Fi parts are greyed with their reason |
| Any computer that is not a Raspberry Pi, with a Wi-Fi radio | yes | yes (if its radio has AP mode) | **not offered** | Client OR hotspot, switching with a timer; *Both at once* greyed: "Both at once is offered on a Raspberry Pi only." |
| Raspberry Pi, built-in radio only (CYW43455 on Pi 3B+, 4 and 5; `brcmfmac`) | yes | yes | **yes, on one channel** (measured on a Pi 5, 3.2), only while the base station is on 2.4 GHz or a non-DFS 5 GHz channel | Client, hotspot, or both on the one radio; in dual mode the hotspot takes the client's channel and *Lock this network to 2.4 GHz* is offered |
| Any computer with a second radio (a USB dongle) | - | - | - | **Not supported**: the second radio is listed read-only, "not used by SkyCtl"; only the first (on a Pi, the built-in) radio is managed |
| A radio whose driver lacks AP mode | yes | no | - | *Host the hotspot* greyed: "this radio's driver does not offer access point mode" |

**Which radio is managed**: on a Raspberry Pi, the built-in one (on the SDIO bus, `brcmfmac`); on another computer, the first radio
NetworkManager lists that is not on USB, else the first. It is remembered by its permanent MAC, so a second radio plugged in later never
takes its place.

**The capability check for dual mode** (the server computes it; the page only shows it): the device tree model starts with
`Raspberry Pi`; the built-in radio's "valid interface combinations" (from `iw phy <phy> info`) allow a `managed` and an `AP` interface
together; and its client is on a channel that allows an AP (or *Lock this network to 2.4 GHz* is ticked). When it fails the answer says
why (`not_a_pi`, `no_ap_mode`, `combination_not_offered`, `client_on_dfs_channel` with the channel, `iw_missing`).

### 3.2 One radio, both jobs (the Pi's built-in radio)

**Measured on the owner's Pi 5 on 2026-12-20** (built-in radio `wlan0`, `brcmfmac`, kernel 6.18 rpt, Debian 13 trixie, NetworkManager
1.52, `iw` 6.9; the box stayed reachable over Ethernet throughout; every test profile and interface was removed afterwards):

1. `iw list`, valid interface combinations: `#{ managed } <= 1, #{ AP } <= 1, #{ P2P-client } <= 1, #{ P2P-device } <= 1, total <= 4,
   #channels <= 1`. **One built-in radio can run a client and an AP at once, on one channel**: the AP sits on the client's channel.
   This matches the driver's own comment ("`#STA <= 1, #AP <= 1, channels = 1`") and the owner's earlier experience.
2. **On a DFS channel it fails.** With the client on 5 GHz channel 60, the AP did not start: `wpa_supplicant` logged
   `Frequency 5300 (primary) not allowed for AP mode, flags: NO-IR RADAR` and `Could not select hw_mode and channel`, and NetworkManager
   reported "Hotspot network creation took too long" (a misleading supplicant message; the page must say the real reason). An AP is not
   allowed on a channel that needs radar detection, and our hotspot profile's `band bg` conflicts with any 5 GHz client anyway.
3. **With the client on 2.4 GHz it works.** The client profile was locked to `band bg` (it picked channel 11), then:

```
sudo iw dev wlan0 interface add ap0 type __ap
# wait until `nmcli -t -f DEVICE,STATE device` lists ap0 as disconnected (about 3 s): activating at once fails with "device is not available"
sudo nmcli connection add type wifi ifname ap0 con-name <profile> autoconnect no ssid <name> \
     802-11-wireless.mode ap 802-11-wireless.band bg 802-11-wireless.channel <the client's channel> \
     ipv4.method shared wifi-sec.key-mgmt wpa-psk wifi-sec.psk <password>
sudo nmcli connection up <profile> ifname ap0
```

   `ap0` came up with `10.42.0.1/24` (that test used `ipv4.method shared`; the product does not, see 3.3 and the steps in 9.1); `wlan0` stayed on the home Wi-Fi on the same channel and kept its internet (ping). A harmless
   `dnsmasq` warning (`chown of PID file failed: CAP_CHOWN`) appeared. `ap0`'s MAC is a locally administered one, different from
   `wlan0`'s.

**Not yet verified**: a phone actually joining that AP (none was tried; a laptop's scan did not show the beacon, inconclusive),
throughput, what happens when the client moves to another channel, and persistence across a reboot (`iw ... interface add` is not
persistent: the helper creates `ap0` at each boot). These are hardware rows (section 9).

What the design does on one radio, from those facts:

- **The base station must be on 2.4 GHz or a non-DFS 5 GHz channel** (36 to 48, 149 to 165, where the country allows an AP there; with
  country `00` most 5 GHz channels are `no IR`). The page shows the client's band and channel, and dual mode on the built-in radio offers
  **Lock this network to 2.4 GHz** (`802-11-wireless.band bg` on the client profile, the measured working setup), on by default when the
  person turns dual mode on. When the client sits on a DFS channel, *Both* is greyed with the reason in words: "Your network uses 5 GHz
  channel 60, where a hotspot is not allowed (radar channel). Lock this network to 2.4 GHz to use both at once." (Decision 15.)
- **The hotspot's channel is set to the client's** when the helper brings it up (`802-11-wireless.channel` and `band` from `iw dev wlan0
  info`), as measured. **When the client changes channel** (a roam, the router moving), the follower moves the hotspot (3.6). The rule is:
  **the base-station connection always wins**; the hotspot follows or waits.
- **Activation waits for `ap0`** to appear in NetworkManager as `disconnected` (up to 10 s, then an error with the reason), never
  activates at once.
- **The error text is ours**, not NetworkManager's: the helper reads the supplicant's reason (`not allowed for AP mode`, `NO-IR`,
  `RADAR`) and answers `ap_channel_not_allowed` with the channel, which the page turns into the sentence above.
- **Firmware stability.** A public report of the same setup (raspberrypi/linux issue 7092: Pi 5, Raspberry Pi OS trixie, kernel 6.12,
  firmware 7.45.265) has the firmware crash about one time in four when a particular client dropped without a deauthentication (a phone did not
  trigger it); after the crash NetworkManager marked `ap0` unmanaged and it disappeared. The helper watches for `ap0` vanishing and
  recreates it (at most a few times an hour, logged as `wifi_ap_recreated`), and the hardware rows measure it.
- **NetworkManager does not create the virtual interface**: the helper creates `ap0` (on the built-in radio's `phy`, found by its
  permanent MAC, not by name) before NetworkManager activates the hotspot, at boot (`skyctl-wifi-boot.service`) and on demand.
- **Bluetooth shares the chip.** The ZWO AM3 is driven over Bluetooth through the same CYW43455; a busy 2.4 GHz AP and a station on one
  antenna may starve it. Unmeasured: a hardware row. (With no dongle there is no way around this; if it bites, dual mode is not
  used while the mount is on Bluetooth, and the page says so.)
- **Scanning while serving** is limited (an OpenWrt user reports that a `brcmfmac` survey ends the multi-interface state): in
  same-radio mode *Change network* warns that the hotspot's phones drop for a few seconds.

### 3.6 Following the network's channel (built 2026-12-25)

**The follower** is `skyctl-wifi-helper follow`, run by `skyctl-wifi-follow.service`. The helper (re)starts it each time it starts a hotspot
beside a network; it ends by itself when there is no dual hotspot, up or waiting. It is never enabled, so after an upgrade it starts with the
next start of the hotspot (off and on, or a reboot). Every 10 s it reads its state files, `iw dev`, `iw dev wlan0 info` and
`nmcli device`; these looks are not logged.

| The network | The follower |
|---|---|
| Same channel as the hotspot | nothing |
| Another allowed channel, held 30 s | restarts the hotspot there, band and channel (`wifi_ap_rechannelled`); the client's profile and connection are not touched |
| After 4 moves within 10 minutes | the next move needs the channel to hold 5 minutes |
| A channel no AP may use (radar, no-IR, disabled), held 10 s | takes the hotspot down and removes `ap0` (`wifi_ap_waiting`); brings it back after 30 s on an allowed channel (`wifi_ap_resumed`) |
| The hotspot will not start | waits, tries again after a minute |
| Not joined for 60 s | takes the hotspot down once so the radio is the client's; after 60 s more it puts it back on its old channel, joined or not |
| Not joined for 60 s while the hotspot waits (for any reason) | puts it back on its last channel: a box with no network keeps a way in |
| Not joined, for less | nothing: no channel, no decision |

- A hotspot that waits is kept in `state.json` (`suspended`), with its end time and its rescue mark. *Turn off now*, a new *Apply* or
  *Go back* end the waiting. A boot with the network on a radar channel now waits too, instead of failing.
- While a change waits for Keep the follower does nothing. It takes the helper's lock only around a change, and reads the state again under it.
- **A way back, or a boot, whose hotspot does not start** (amended 2026-12-25) leaves it waiting with the reason `restore`, and the follower tries
  it until it starts, the person turns it off or its time is up: on `ap0` as above, or on the radio itself about once a minute. Seen on the
  owner's Pi 5 (CYW43455): after a change went back, NetworkManager joined another saved network on the idle `ap0` while the helper brought the
  client up on `wlan0`, the radio's firmware trapped, and the hotspot was lost. So the helper removes `ap0` before the profiles are put back,
  sets `autoconnect no` on every `ap0` it makes, and reconnects only what was on the Wi-Fi radio, more than once if NetworkManager says it
  failed. The cause is read from that journal; the fix has run against the fake radio only, not on a real one.
  The same trap was seen at an apply the same day: a reload made while `ap0` was free let NetworkManager join a saved network on it. So the
  hotspot's profile is written and reloaded before `ap0` is made, and an apply tries the client's `up` twice and the dual hotspot's up to three
  times before it goes back.
- The status (`status.wifi.hotspot_waiting`) puts a line in the status bar and on the Wi-Fi page. The server writes the three events into the
  app's event journal; systemd's journal has them from the helper.

**What the radio does when the client wants to move while the AP is up.** The combination says `#channels <= 1`; what `brcmfmac` and its
firmware do about it is mostly **unproven**. Seen once, in the log of the owner's Pi 5 on 2026-12-25, during an *Apply*:

- With the AP up (the network had been locked to 2.4 GHz until that change), the client associated on 5 GHz channel 157: the radio did not
  refuse the move. Whether the AP was still beaconing then, and where, is not in the log.
- Restarting the AP dropped the client: the kernel logged `brcmf_cfg80211_stop_ap: setting AP mode failed -52`, the client disconnected
  (`locally_generated=1`) and was joined again **3 s later**. So a move of the hotspot may cost the network a few seconds. It happens only
  when the channel has changed and held, and this is why moves are debounced and counted.

Not known, and on the hardware checklist: whether the firmware refuses some moves while the AP is up (then the client stays on a weaker access
point and nothing is seen to change); whether the firmware moves the AP along with the client by itself (then the restart is redundant);
whether `iw dev wlan0 info` names a channel while the client is between two access points; and whether removing `ap0` disturbs the client. Not
built: noticing an AP that vanished with no change of channel (the firmware crash of issue 7092).

### 3.3 NetworkManager details that matter

- **No routing on the box (the owner's decision of 2026-12-20).** A phone on the hotspot reaches the box and nothing else: not the
  internet, not the home network. NetworkManager's shared mode (`ipv4.method shared`) cannot do that: it always turns forwarding on and
  sets up NAT, and its own per-connection `ipv4.forwarding` switch (NetworkManager 1.54 and later; Debian 13 ships 1.52) is documented as
  ignored for `shared`. A shared profile plus a firewall rule dropping the forwarded traffic would still hand the phone a default gateway
  and DNS that lead nowhere. So the hotspot profile is **`ipv4.method manual`, `ipv4.addresses 10.42.0.1/24`, `ipv4.never-default yes`**
  (`ipv6.method link-local`), and the helper runs **its own `dnsmasq`** for that interface only (the `dnsmasq` binary from
  `dnsmasq-base`, already installed; a unit `skyctl-wifi-dhcp.service` started and stopped with the hotspot) with:
  `interface=<hotspot interface>`, `bind-dynamic`, `port=0` (no DNS server at all), `dhcp-range=10.42.0.10,10.42.0.100,12h`,
  `dhcp-option=3` and `dhcp-option=6` with no value (no router, no DNS server sent), `dhcp-authoritative`, a lease file under
  `/run/skyctl-wifi/`. As a second line, while the hotspot is up the helper installs an `nftables` table of its own (`inet skyctl_wifi`)
  that drops forwarded traffic into and out of the hotspot interface, so nothing else on the box (another shared connection, Tailscale,
  a container runtime) that turns forwarding on can route the hotspot.
- **What the phone does then.** With no router in its lease, an iPhone treats the Wi-Fi as local only and keeps using mobile data for
  the internet (an empty router option is how accessories get that behaviour, per Apple's developer forum); it may show *No Internet
  Connection* under the network name. Android may ask whether to stay connected to a network without internet. The hotspot card says
  so, once, in words: "Phones on this hotspot reach only this box. Your phone keeps using mobile data for the internet and may say
  *No Internet Connection* here: that is expected. If it asks, choose to stay connected." The box is reached at `http://10.42.0.1` (and
  `<name>.local`, which mDNS resolves without a DNS server).
- **The address is pinned** (`10.42.0.1/24`) so it never moves; the guide and the UI print it.
- **Sharing the box's internet** with the hotspot is not offered, now or later (decision 17).
- **Security**: `wifi-sec.key-mgmt wpa-psk` (WPA2-Personal) for the hotspot; `sae` (WPA3) is offered only where the radio lists SAE for AP
  mode, and not in the first build (decision 9). `pmf optional`. No open hotspot (key-mgmt `none` is refused).
- **Hidden SSID** (`802-11-wireless.hidden`) is not offered: it does not hide the network from anyone who looks, and makes joining from
  an iPhone harder (decision 13).
- **Country (regulatory domain)**: a fresh Pi has country `00` (`iw reg get`); Wi-Fi may be blocked (rfkill) until a country is set,
  and the allowed channels and AP use depend on it. The section shows the country and sets it through the helper (Raspberry Pi OS:
  `raspi-config nonint do_wifi_country <CC>`; elsewhere `iw reg set` plus the distribution's persistent setting); the hotspot is greyed
  until a country is set (decision 12). The owner's Pi currently reports a generic regulatory domain, which limits channels and power.
- **rfkill**: a soft-blocked radio is shown as such, with *Unblock* through the helper.
- **Binding a profile to the radio**: `802-11-wireless.mac-address` makes a profile apply only to the device whose **permanent** MAC
  matches (NetworkManager's own definition). Interface names follow probe order and are never relied on. Every profile the helper
  writes is bound to the managed radio's permanent MAC (`ethtool -P`, or sysfs when `addr_assign_type` is 0), so it never lands on a
  second radio that happens to be plugged in. The same-radio `ap0` is the exception: a virtual interface has no permanent MAC of its own, so its profile is bound by
  interface name to the `ap0` the helper itself created on the right `phy`.
- **Profiles we may change**: only keyfile profiles in `/etc/NetworkManager/system-connections/` (Raspberry Pi OS stores them there). A
  profile made by netplan (Ubuntu) or living under `/run` is shown read-only with its reason ("made by netplan: change it there"); a
  computer where NetworkManager does not manage Wi-Fi gets the whole section read-only.

**Addendum (2026-12-21): the box's own names (ADR 0085).** The `port=0` and "no DNS server sent" above hold while the Secure address is off. With it on, the same `dnsmasq` answers DNS for the box's own names only (`<id>.<dedicated-domain>`, its IP-encoding names, the box's `.local` name) with `10.42.0.1`, refuses every other query (also `captive.apple.com`, which is never spoofed), has no upstream (`no-resolv`, no `server=`), and DHCP option 6 points at the box; option 3 stays empty and the forwarding drop stays, so there is still no routing. Unverified: whether iOS uses a DNS server on a Wi-Fi without a router, how a phone with mobile data behaves, and the captive-portal sheet (hardware-checklist rows). See the [ADR 0081 addendum](../adr/0081-the-box-manages-its-wi-fi-through-a-root-helper-with-confirm-or-revert.md) and [secure-address.md](secure-address.md).

### 3.4 Detecting radios

Read without root, every time `GET /api/wifi` is asked:

- `iw dev` and `/sys/class/net/*/phy80211/name`: the network interfaces per `phy`.
- `iw phy <phy> info`: "Supported interface modes" (contains `AP` or not), "valid interface combinations", bands and which channels are
  `no IR` or `radar detection` (not usable for an AP). `iw` is not installed on every system (it was missing on the owner's Pi): the
  package depends on it (`Depends: iw`), and without it the radio shows "unknown capability" and dual mode is greyed with that reason.
- `/sys/class/net/<if>/device` (the bus: `sdio`/`mmc` for built-in, `usb` otherwise) and the driver name, to find the managed radio.
- `/proc/device-tree/model` (the Raspberry Pi check for dual mode).
- the permanent MAC, `nmcli -t` for devices, active connections and saved profiles (no `-s`: no secrets), `rfkill -J`, `iw reg get`,
  and `ip -j addr` for every address of every interface (Ethernet and Tailscale included).

The managed radio is named on screen as *Built-in Wi-Fi* on a Pi (*Wi-Fi* elsewhere), never by its interface name, which is shown
small for the person debugging over ssh. Any other radio is one read-only line, *Another Wi-Fi radio: not used by SkyCtl*.

### 3.5 Finding the box: mDNS, the iPhone hotspot, addresses on screen

- `avahi-daemon` publishes `<name>.local` on every interface. On the box's own hotspot `.local` usually works (the guide says so); on
  the home network it works.
- **On an iPhone Personal Hotspot it does not**, as the owner saw. Apple says Personal Hotspot is meant for client-to-internet traffic,
  not local discovery, and developers report that since iOS 18 multicast is not delivered between hotspot clients and IPv4
  client-to-client traffic fails in some cases. The answer is not more mDNS but **a fixed address on that network**, reached by its
  number. The design offers *Always use this address on this network* (freeze the address the network handed out, with its gateway and
  DNS) and typed fields under *Fixed address*. For a small range such as an iPhone's `/28` (DHCP hands addresses from the bottom), the
  hint suggests the top address of the range, and NetworkManager's duplicate-address detection (`ipv4.dad-timeout`) is switched on so a
  collision fails visibly (and the rescue hotspot comes up) instead of silently sharing an address. Nothing about the iPhone is
  hard-coded: the hint reads the network's own lease.
- Whether avahi answers on each interface with that interface's own address (so a phone on the hotspot is not told the home-network
  address) is to be checked on the Pi (9.1).
- **Addresses on screen**: the Wi-Fi section starts with *How to reach this box* (each address, the network it is on, Copy, and which
  one you are using now: the server knows the local address the request came in on). The status bar's box name opens the same list (the
  web PR decides the exact place under ADR 0022 and the status bar's rules).

## 4. Where it lives in the app

"Setup" in the owner's words can mean three places: the Settings modal (ADR 0056: box-level settings, the gear in the header), the
first-run setup (ADR 0060), or the *Setup* group of closed rows on every tab and on More (ADR 0078). Wi-Fi is a property of the box, not of
tonight's session, so by ADR 0056 it is a **Settings section**: `registerSection({ id: 'wifi', group: 'box', order: 25, scope: 'box',
safeDuringRecording: true })`, deep link `#settings/wifi`. The *Setup* group on More gets one closed row, *Wi-Fi: Home network, hotspot
off*, that opens it (`openSettings('wifi')`). The first-run setup gets nothing new now (the box is already reachable when the wizard
runs); a later step *Field Wi-Fi* may be added there (decision 1).

## 5. The Wi-Fi section

### 5.1 Content, top to bottom

1. **Pending change bar** (only while a trial runs): *Keep these Wi-Fi settings? Going back in 4:32.* [Keep] [Go back now]. The same
   message sits in the status bar on every screen (a status-bar message, ADR 0022), with a link here.
2. **How to reach this box**: `http://<name>.local`, then each IPv4 address with its network (*Home Wi-Fi*, *Hotspot SkyCtl-xxxx*,
   *Ethernet*, *Tailscale*), Copy, and the tag *You are here* on the one this page came through.
3. **Mode** (the one radio's job): *Join a network* (the hotspot on demand, switching with a timer), *Hotspot only*, *Both at once*
   (dual mode, Raspberry Pi only), *Off*. *Both at once* is greyed with the capability check's reason where it fails. Choosing it ticks
   *Lock this network to 2.4 GHz* (decision 15) and says why in one line: "On one radio the hotspot shares your network's channel; a
   5 GHz radar channel cannot host it."
4. **Network connection**: the network it is on, signal, **band and channel** (*5 GHz, channel 60
   (radar channel)*), address; in same-radio dual mode, *Lock this network to 2.4 GHz*; *Change network* opens the scan list
   (choosing another network **replaces** the current one: the box knows one network, ADR 0103; there is no list of saved networks, no *Forget* and no
   order, ever). The network opens to: *Password* (write-only: "saved, not shown"; *Replace*) and *Address: Automatic / Always use this address
   here / Fixed* (address with prefix, gateway, DNS).
5. **Hotspot**: its name (SSID), *Password: hidden* with *Show* (Admin; the password and a QR code to join) and *New password*, band
   (2.4 GHz default; 5 GHz only where the radio and the country allow an AP there; in dual mode "follows your network"), its
   address (`10.42.0.1`, fixed).
   - **When it starts**: *Only when I turn it on* / *At start-up* / *When no known Wi-Fi is found* (the rescue hotspot, see 6.4).
   - **On now**: [Turn on] with *for 30 min / 1 h / 4 h / until I turn it off*; when on: the countdown, [Extend 30 min], [Turn off].
   - In dual mode the duration defaults to *until I turn it off* (nothing to go back to); with switching, to 30 minutes.
6. **Network status** (added 2026-12-21, at the owner's request, inside this page, below *Hotspot* and above *Advanced*; one collapsible
   section, closed on a phone and open on a wide screen, nothing remembered): `GET /api/network`: each interface that is up in words
   (kind, up, speed, MTU), its addresses with prefix and a 44 px copy icon (the clipboard, or the old `copy` command on plain `http://`,
   or the text selected with a message when the browser refuses), a Wi-Fi radio's role, network name, band, channel and signal, the line
   *Internet goes out through eth0 via 192.0.2.1*, the DNS servers (copyable) and a nested closed *Routes* table. It reads on opening and
   every 10 seconds only while open and the tab is visible. Not available: the box's reason and nothing else. No MAC address.
7. **Advanced** (closed): *Country* (regulatory domain), the confirm window (5 minutes; 2, 5 or 10), interface names and MACs,
   *Unblock radio* when rfkill blocks it.

Every change is a draft until **Apply**. Apply opens a short sheet that says what will change and, when the change cuts the path this
page uses, **where to find the box afterwards** ("Join *SkyCtl-xxxx* and open `http://10.42.0.1`", or "Join *your phone's hotspot* and
open `http://<the fixed address>`"), computed by the server from the plan. Then *Apply and keep for 5 minutes*.

### 5.2 Phone and iPad/laptop layouts

- **Phone** (the Settings sheet's second level): one column in the order above; *Mode* is a segmented control; *Network connection* and *Hotspot* are closed rows with a one-line summary that open in place. The pending bar
  is fixed at the top of the sheet (the sheet scrolls; the page does not, ADR 0022). Apply is a full-width button at the sheet's foot,
  shown only while there is a draft.
- **iPad and laptop** (the Settings dialog): two columns. Left (about 300 px): *How to reach this box* and *Mode*. Right: the detail (*Network connection* or *Hotspot*), Advanced at the bottom. The pending bar
  spans both columns at the top; Apply sits at the right column's foot.
- Touch targets 44 px (density B), no literal text (keys under `settings.wifi.*`), the red theme applies, no new colour.

### 5.3 States and greying (ADR 0021: greyed with the reason written under it, never hidden)

| Condition | What is greyed | Reason shown |
|---|---|---|
| No Wi-Fi radio | Mode, Network connection, Hotspot | "This computer has no Wi-Fi radio." Addresses still listed |
| NetworkManager absent or not managing Wi-Fi | every change | "SkyCtl changes Wi-Fi through NetworkManager, which does not manage it on this computer." |
| A profile made by netplan or living in `/run` | that profile's fields | "Made by netplan: change it there." |
| Helper or its polkit rule missing (a hand install) | every change | "The package's Wi-Fi helper is missing: reinstall the package." |
| Not signed in as Admin (a password is set) | every change, Show password | "Admin only: sign in with the password." |
| A trial is pending | every change but Keep and Go back | "Keep or go back first." |
| A recording runs | Apply, Change network, Turn on | "Would change the network during the recording; you can do it when it ends." Keep, Go back, Turn off and Extend stay (decision 5) |
| Country not set | Hotspot (all of it) | "Set the country first (Advanced): the radio may not transmit as a hotspot until then." |
| Radio without AP mode | *Hotspot only*, *Both at once*, the hotspot | "This Wi-Fi radio's driver does not offer access point mode." |
| Not a Raspberry Pi | *Both at once* | "Both at once is offered on a Raspberry Pi only." |
| A Pi whose radio does not offer the combination | *Both at once* | "This radio cannot serve a hotspot while it is joined to a network." |
| The client on a DFS (radar) channel and the 2.4 GHz lock unticked | *Both at once* | "Your network uses 5 GHz channel {channel}, where a hotspot is not allowed (radar channel). Lock this network to 2.4 GHz to use both at once." |
| A second radio | its line | "Another Wi-Fi radio: not used by SkyCtl." |
| `iw` missing | *Both at once*, the capability line | "Cannot read what the radio can do (the `iw` program is missing)." |
| 5 GHz not allowed for an AP here | the 5 GHz band choice | "This radio may not host a hotspot on 5 GHz in this country." |
| A change that leaves no way in | Apply | "This would leave no way to reach the box (no network, no hotspot, no Ethernet)." |
| The radio is blocked (rfkill) | *Mode* | "This radio is switched off (blocked)." with *Unblock* |

## 6. Confirm or revert, timers and never being locked out

### 6.1 Two timers, kept apart

- **The confirm window** (safety): after any change that touches the live network, the box goes back to the last settings that worked
  unless someone presses *Keep* within N minutes (default 5). Like a router's firmware.
- **The hotspot duration** (the owner's "reversal after N minutes", today's `--minutes`): the hotspot turns itself off after the chosen
  time and, without dual mode, the box rejoins its network. Turning the hotspot on for a duration needs no *Keep*: the duration is its own
  way back. *Until I turn it off* on the radio that carried this page's path does go through the confirm window.

### 6.2 The flow

1. The page sends the plan (`PUT /api/wifi/config`). The server checks it (validation, the lock-out rule, the recording rule, the
   trial rule, the dual-mode capability), writes the request for the helper and starts `skyctl-wifi@apply.service`.
2. The helper (root) validates it again, **copies the keyfiles it will touch** to `/var/lib/skyctl/wifi/lkg/` (root, 0600) and records
   the active connections: that is the *last known good* (LKG). It **schedules the way back first** (`systemd-run
   --on-active=<N>m --unit=skyctl-wifi-revert ... revert`), as the old `skyctl-hotspot up` did, then writes the trial state (id, boot id,
   monotonic deadline, the summary), and only then changes the profiles and activates them. New profiles are written with
   `autoconnect no` during the trial.
3. The server reads the trial state and reports it (`GET /api/wifi`, `status.wifi.trial`): the status-bar message and the section's bar.
4. **Keep** (`POST /api/wifi/confirm {trial_id}`) from any device that reaches the box: the helper checks that the planned connections
   are up (else it answers `not_up`, and the page offers *Keep anyway*) (built 2026-12-21: the page sends `{trial_id, force: true}`, the server forwards `force` to the helper, which then skips only that check; the change keeps waiting after a `not_up`), stops the revert timer, sets each profile's autoconnect to its
   planned value and makes this the new LKG.
5. **No Keep** within the window: the timer runs the helper's `revert`: the LKG keyfiles are put back, the trial's new profiles are
   deleted (and a same-radio `ap0` it created is removed), NetworkManager reloads, the remembered connections are brought up. A journal
   event `wifi_reverted` (by `timer`) and an audit record.
6. **Go back now** (`POST /api/wifi/revert`) does the same at once.

Deadlines are **monotonic and tied to the boot id**, never the wall clock: a Pi without a clock battery may come back hours off after a
power cut (the same concern as PR #834's Q8).

### 6.3 What survives a reboot or a crash

- The app crashing or restarting changes nothing: the timer and the state belong to root and systemd, not to the app (ADR 0057).
- **A reboot during a trial counts as "not kept"**. The transient timer does not survive a reboot, so a oneshot,
  `skyctl-wifi-boot.service`, runs **before NetworkManager** at every boot: if the state says a trial was pending under another boot id,
  it restores the LKG keyfiles and removes the trial's new files before NetworkManager reads them, then records `reverted_at_boot`. The
  page says so once: "The box restarted before the Wi-Fi change was kept, so it went back."
- The hotspot duration timer does not survive a reboot either; after a reboot the hotspot follows its *When it starts* rule (in
  same-radio dual mode the boot unit recreates `ap0` first).
- The LKG and the trial state are on the internal disk (`/var/lib/skyctl/wifi/`), never the capture drive. `state.json` holds no secret
  (0644, the app reads it); the keyfile copies are root-only (0600).

### 6.4 Never locked out

- **The lock-out rule**: the server and the helper refuse a plan after which the box would have no way in: no client connection
  configured to join automatically, no hotspot that starts by itself, and no Ethernet link (409 `error.wifi.would_lock_out`).
- **The rescue hotspot** (on by default once a hotspot profile exists; decision 3): `skyctl-wifi-boot.service` has a second step after
  NetworkManager is up: if no Wi-Fi or Ethernet connection is active after 90 s, it starts the hotspot for 30 minutes, then lets the
  radio try the known networks again, and repeats. In dual mode the hotspot simply starts with the box.
- **The person connected through the radio being changed** is told before Apply (5.1) where to find the box, and the window gives them
  time to get there and press Keep; if they cannot, the box goes back.
- Over ssh or the console, `sudo systemctl start skyctl-wifi@revert.service` goes back to the last known good and
  `sudo systemctl start skyctl-wifi@hotspot-off.service` turns the hotspot off (the helper's own units, no new program); a reboot during
  a trial goes back (6.3). Plain `nmcli` still works too, and the helper takes NetworkManager's live state as the truth at its next read.

## 7. Server routes

All under `/api/wifi`, added to `crates/server/data/api-routes.json` and the OpenAPI golden. Changes carry the tag **`security`** (Admin
only, ADR 0065: a route that can take the box off its network or open a new one is security-relevant), accept `Idempotency-Key` (ADR
0057) and write an audit record (ADR 0067). While no password is set the box is open (ADR 0064) and anyone on the network can do this,
as with every other security route; the Security page already says so.

| Method and path | Tag | What it does |
|---|---|---|
| `GET /api/wifi` | `read` | `{radio: {id (from the permanent MAC), label, iface, driver, can_ap, bands, ap_bands, blocked, mode} or null, other_radios: [{iface, label}], dual: {available, why_not?, channel?}, client: {network, signal, band, channel, address, method}, hotspot: {exists, ssid, band, address, on, seconds_left, start_rule}, saved: [{id, ssid, method, fixed?, autoconnect, priority, editable, why_not?}], addresses: [{iface, network, kind, ipv4, prefix, ipv6?}], you_are_on, country, trial?, last_revert?, nm: {present, manages_wifi}, helper: {present}}`. No password, no PSK, no secret of any kind |
| `POST /api/wifi/scan` | `settings` | Rescan and answer the networks seen (`ssid`, signal, security, band, channel). In dual mode the hotspot's phones drop for a few seconds (the page warns); refused (409) in *Hotspot only* mode |
| `PUT /api/wifi/config` | `security` | The plan: the mode (`client`, `hotspot`, `both`, `off`), the 2.4 GHz lock, the network to join and its saved settings (a password only when it is new or replaced; write-only), the hotspot's settings. A plan that changes nothing live is stored and answers `{trial: null}`; one that does answers `{trial: {id, seconds_left}, find_me: [..]}` |
| `POST /api/wifi/confirm` | `security` | `{trial_id}`, *Keep*. `{kept: true}` or 409 `error.wifi.not_up` (body `{force: true}` to keep anyway) |
| `POST /api/wifi/revert` | `security` | Go back to the last known good now |
| `POST /api/wifi/hotspot/on` | `security` | `{minutes or null}`; without dual mode this takes the radio off its network for that time |
| `POST /api/wifi/hotspot/off` | `security` | Off now; without dual mode, rejoin the network |
| `POST /api/wifi/hotspot/extend` | `security` | `{minutes}` added to the running duration |
| `POST /api/wifi/hotspot/password` | `security` | `{password?}`: replaces it (or generates 10 characters); the answer carries the new password **once** |
| `POST /api/wifi/hotspot/reveal` | `security` | Answers the current password and the join QR payload (`WIFI:T:WPA;S:..;P:..;;`); audited as a reveal. `POST`, not `GET`, so it is never cached or prefetched |
| `PUT /api/wifi/country` | `security` | `{country: "FR"}` (ISO 3166 alpha-2 from the system's list) |
| `POST /api/wifi/unblock` | `security` | rfkill unblock of the managed radio |
| `POST /api/test/wifi/expire` | `test` | Simulator only (test routes on): fires the confirm or hotspot timer now |

Errors (keys in `messages.en.json`): `error.wifi.invalid` (with the field), `error.wifi.trial_pending`, `error.wifi.refused_while_recording`,
`error.wifi.would_lock_out`, `error.wifi.no_ap_mode`, `error.wifi.dual_not_available` (with `why_not`), `error.wifi.country_unset`,
`error.wifi.not_editable` (netplan), `error.wifi.not_up`, `error.wifi.ap_channel_not_allowed` (with the channel),
`error.wifi.helper_missing` (503), `error.wifi.no_networkmanager`.

**Secrets.** A network's password and the hotspot's live only in the NetworkManager keyfiles (root, 0600). The app never stores them, never
logs them, never puts them in the journal, the audit log, the diagnostics bundle or an error. The request file that carries a new password
to the helper is on tmpfs, 0600, and the helper deletes it after reading. The only answers that carry a secret are the two hotspot
password routes above, both Admin and audited.

**Audit records** (no secret in any): `wifi.config` (summary: mode, network names, method, which fields changed), `wifi.confirm`,
`wifi.revert` (who: `person`, `timer`, `boot`), `wifi.hotspot_on`, `wifi.hotspot_off`, `wifi.hotspot_password_new`,
`wifi.hotspot_password_reveal`, `wifi.country`, `wifi.unblock`. The journal gets the events the page shows (`wifi_trial`, `wifi_kept`,
`wifi_reverted`, `wifi_hotspot`, `wifi_ap_recreated`), without network names beyond the hotspot's.

**Status.** `status.wifi = {trial: {id, seconds_left} | null, hotspot: {on, seconds_left} | null, addresses_seq}`: small, so the status
bar can show the countdown; the status golden changes in the server PR.

## 8. The root helper and polkit (the remote helper's pattern, with one difference)

- **`skyctl-wifi-helper`**, a small Rust binary of its own crate (`crates/wifi-helper`: `std`, `serde_json`, no network, no async),
  installed as `/usr/lib/skyctl/skyctl-wifi-helper`. Rust rather than shell because it must parse and validate a request (SSID bytes,
  passwords, addresses, prefixes, country codes), manage the LKG and the same-radio `ap0`, and be unit-tested with a fake `nmcli`, `iw`,
  `systemd-run` and `systemctl` on its `PATH` (the way `remote/helper.rs` tests `tailscale`).
- **`skyctl-wifi@.service`**, a template oneshot started by the app: the instance is the verb (`apply`, `confirm`, `revert`, `scan`,
  `hotspot-on`, `hotspot-off`, `hotspot-extend`, `password`, `reveal`, `country`, `unblock`). The polkit rule written by
  `skyctl-user --write-rules` lets the service account **start** exactly these instances and nothing else (the `skyctl-remote@` rule's
  shape).
- **The one difference from ADR 0069's helper**: that helper reads nothing from the caller. This one needs input (a network name, a
  password, an address), so it reads **one request file** from `/run/skyctl-wifi/request.json` (a tmpfs directory created by
  `systemd-tmpfiles`, owned by the service account, 0700). The helper opens it with `O_NOFOLLOW`, checks it is a regular file owned by
  the service account, at most 8 KiB, reads it once, deletes it, and validates every field against a closed schema (unknown keys refused).
  Answers that carry data (`scan`, `reveal`, `password`) are written to `/run/skyctl-wifi/answer.json`, 0600, owned by the service
  account, and the app deletes them after reading. Nothing in a request is ever a command line, a file path or an interface name (the
  helper finds the managed radio itself, by its permanent MAC); a request can do no more than the Admin route allows.
- **`skyctl-wifi-boot.service`**, enabled by the postinst: the LKG check before NetworkManager, the same-radio `ap0` when dual mode is
  configured, and the rescue hotspot step after NetworkManager (two phases or two units; the build PR decides).
- **The same-radio steps** (as measured on the owner's Pi 5, 3.2): read the client's channel (`iw dev <client> info`) and refuse a
  channel that is `no IR` or `radar` for an AP (`ap_channel_not_allowed`); create `ap0` on the built-in radio's `phy` (`iw phy <phy>
  interface add ap0 type __ap`); wait until NetworkManager lists `ap0` as `disconnected` (up to 10 s); write or update the hotspot
  profile on `ap0` with `band` and `channel` set to the client's; `nmcli connection up <profile> ifname ap0`; then watch: the client's
  channel changing (restart the hotspot on the new one, or keep it down with the reason) and `ap0` vanishing (recreate it, a few times an
  hour at most). Without dual mode the hotspot profile sits on the radio itself (`mode ap`, `band bg`, the no-routing setup of 3.3).
- **Reads need no root**: the app runs `nmcli -t` (no `-s`), `iw`, `ip -j`, `rfkill -J` and reads `/run/skyctl-wifi/state.json` itself.

**`skyctl-hotspot` is retired (the owner's decision of 2026-12-20).** The helper, the API and the Settings section replace it. The
plan:

- It stays in the package until the release that ships the Settings section, and is removed in that same release, never before (a
  box must always have a way to run its hotspot): `packaging/skyctl-hotspot` and its install line in `crates/server/Cargo.toml` (the
  package's asset list) go; the postinst leaves no `/usr/bin/skyctl-hotspot` behind; `docs/reference/configuration.md`, the hardware
  checklist's hotspot rows, `docs/guide/install.md` and `docs/guide/hotspot.md` are rewritten for the section (the guide keeps its
  name and place, *Field networking*, and its links from `getting-started.md`, `phone-setup.md`, `pi-setup.md` and `features.md` stay
  valid); ADR 0010's mention is history and stays.
- **Profiles made by the old command (removed from the page 2026-12-21, at the owner's request)**: the helper still finds an existing
  access-point profile on its first read and still has the `adopt` verb and the route `POST /api/wifi/adopt` (the answer of
  `GET /api/wifi` still lists `adoptable`), but the page no longer offers *Use this hotspot* (a section called "A hotspot made earlier"
  was confusing). A box that has such a profile therefore shows the page as for any box with no hotspot made by this page: the hotspot row
  says none and *Make a hotspot* creates a new one with its own name and password (the old profile is left alone and unused). The old
  `hotspot.previous` file is read once as a last known good when none exists, then removed.
- **The installer's hotspot (SkyCtl OS, Nightbase layer contract)**: a person who turns the hotspot on in SkyCtl Imager gets a NetworkManager
  profile `nightbase-hotspot` written at first boot, and SkyCtl OS sets `/etc/nightbase/network.d/hotspot.enabled` to `false` so that Nightbase
  never starts it (one owner of the radio). The `start` verb, after NetworkManager is up, therefore **adopts it once**: when that switch says
  `false`, the profile exists and is a WPA2 access point, and this helper has no hotspot of its own (no `hotspot` in `config.json`, no trial),
  its name, password, band and channel are written as the helper's own profile (`skyctl-hotspot-ap`, no routing), the mode becomes *Hotspot*
  with the start rule *Boot*, the `nightbase-hotspot` profile is deleted (never two), and the normal start brings the hotspot up in the same
  run. It then shows in Settings, Wi-Fi as on, and is changed or turned off there like any other. No confirm window: nothing was running, so
  nothing can be lost. A profile that is not usable (no password, a password outside WPA2's 8 to 63 characters) and a box with no radio yet are
  logged and left as they are (the radio case is looked at again at the next start). The password is never logged. Without the switch (a plain
  Nightbase box that keeps its base hotspot) nothing is adopted. A box that was flashed before this existed and later turns the hotspot on in
  Settings already worked: the plan writes `skyctl-hotspot-ap`, and `nightbase-hotspot` stays an unused profile that Nightbase never starts.
- **The home network from the installer (Nightbase `nightbase-wifi-<n>`)**: in the same first start, when SkyCtl has no network of its own, **only
  the first** seed network (`nightbase-wifi-1`) becomes this helper's one client network (the profile a plan would write for that name, joined by
  itself) and every `nightbase-wifi-*` profile is deleted (a box written by an older Imager may have several: the others are dropped and the
  number is logged, never a name or password). A seed that turns up on a box that already has its own network is deleted too. The mode becomes
  *Join a network*. Everything from the installer is only a seed: after this first start a setting in SkyCtl changes it and takes over, and a later
  start never applies it again ([ADR 0103](../adr/0103-a-box-knows-one-client-network-and-its-hotspot-never-a-list.md)). **When the installer's
  hotspot comes with a home network, the hotspot does not take the radio at boot**: it gets the helper's own rule *When no known Wi-Fi is found*
  (`StartRule::NoKnown`, the rescue): the home network is joined first, and the hotspot starts (for 30 minutes, repeating) only if nothing is
  connected 90 seconds after the start. Without a home network it starts at every boot (mode *Hotspot*, rule *Boot*).
  **First start (2027-01-02):** the seed is adopted BEFORE the start unit waits (it used to wait on the configuration as it was before the seed,
  which had no hotspot and so no rescue rule, and the rescue hotspot took the radio at the 9th second, before the home network was tried). The
  helper now asks NetworkManager for the home network every few seconds for up to 60 seconds (`nmcli -w 15 connection up`), and records why it
  did not come up in `state.json` (`client_join.reason`: `password`, `not_found`, `no_dhcp`, `never_tried`, `other`; no name, no password). The
  answer of `GET /api/wifi` carries it as `client_join` while the network is still not joined, and Settings > Wi-Fi says it in one calm line; a
  new change, a join, or a restart clears it.
- **Joining another network replaces the profile**: the trial records the old client profile (`remove`), it stays on disk during the trial (the way
  back restores nothing because nothing changed) and is deleted when the change is **kept**; a failed join, *Go back* or the timer leave it as it
  was. The hotspot's profile is never touched, and profiles SkyCtl did not make (for example one added by hand over SSH) are left alone.
- **Over ssh a field user types** the helper's units through `systemctl` (6.4) or plain `nmcli`; there is no new command (decision 16).
  The guide lists those lines.

## 9. Testing plan

- **Helper (Rust unit tests, `crates/wifi-helper`)**: a temporary folder with stand-in `nmcli`, `iw`, `ethtool`, `rfkill`, `systemd-run`,
  `systemctl` and a fake `/etc/NetworkManager/system-connections`; cases: validation (bad SSID, 7- and 64-character passwords, a prefix of
  33, an unknown key, a symlinked request, a request owned by another user), LKG copy and restore, the way back scheduled before the
  change (the stand-in `nmcli` fails mid-apply: the timer exists, revert restores), confirm with `not_up`, the boot check under the same
  and another boot id, the rescue step, the lock-out rule, `ap0` created on the right `phy` and recreated once after it vanishes,
  adoption of `hotspot.previous` and of the old profile.
- **Packaging**: `scripts/test-skyctl-wifi.sh` (like `test-skyctl-remote.sh`): the template refuses unknown instances, the polkit rule
  names only the listed units and the service account; the postinst test checks the boot unit is enabled and, in the release that
  retires it, that no `skyctl-hotspot` is left. Added to the docs and scripts CI job and to `scripts/ci-scope.sh`'s packaging pattern.
- **Server (Rust)**: a `WifiBackend` trait with the real backend (programs found on a `PATH` carried by `Env`, as in
  `remote/helper.rs`) and a simulator backend. Route tests with fake programs: no secret in any answer (a test greps every answer, log
  line, journal event and audit record for the test password), the roles (a Device gets 403 on every `security` route), the recording
  rule, the trial rule, the lock-out rule, the dual-mode capability check (a fake device-tree model and fake `iw` output for a Pi, a
  Pi whose client is on a DFS channel, an x86 laptop), a second radio left untouched and listed read-only, `Idempotency-Key`, `you_are_on`, the API-shape goldens and the OpenAPI golden.
- **Simulator mode**: `SKYCTL_WIFI_SIM=none|laptop|pi|pi-dfs|pi-no-combination|pi-second-radio|netplan` gives canned radios, profiles and
  addresses, a trial that the test route expires at once, and the rescue state.
- **Browser (Playwright, phone and desktop)**: `web/e2e/wifi.spec.ts`: each greyed row says its reason (the table in 5.3); Apply shows
  *where to find the box*; the pending bar and the status-bar message count down; Keep clears them; the expiry shows "went back"; the
  password is shown only after *Show*; no network password ever appears in the page; the tour anchor for the section exists.

### 9.1 The next measurement on the owner's Pi (the main session runs it; the box stays reachable over Ethernet)

What the first measurement did not cover: a phone joining, our own `dnsmasq` instead of `shared`, a channel change, a reboot. Steps
(replace `<ch>`, `<ssid>`, `<password>`; nothing here touches the client profile except step 1's band lock, undone at the end):

1. Lock the client to 2.4 GHz and note its channel: `sudo nmcli connection modify <client profile> 802-11-wireless.band bg`,
   `sudo nmcli connection up <client profile>`, `iw dev wlan0 info | grep channel`.
2. Create the virtual interface and wait for it: `sudo iw dev wlan0 interface add ap0 type __ap`, then repeat
   `nmcli -t -f DEVICE,STATE device | grep '^ap0:'` until it says `disconnected`.
3. The hotspot profile the product will write (no routing): `sudo nmcli connection add type wifi ifname ap0 con-name skyctl-test-ap
   autoconnect no ssid <ssid> 802-11-wireless.mode ap 802-11-wireless.band bg 802-11-wireless.channel <ch> ipv4.method manual
   ipv4.addresses 10.42.0.1/24 ipv4.never-default yes ipv6.method link-local wifi-sec.key-mgmt wpa-psk wifi-sec.psk <password>`, then
   `sudo nmcli connection up skyctl-test-ap ifname ap0`.
4. Our own DHCP, in the foreground: `sudo dnsmasq --no-daemon --conf-file=/dev/null --interface=ap0 --bind-dynamic --port=0
   --dhcp-range=10.42.0.10,10.42.0.100,12h --dhcp-option=3 --dhcp-option=6 --dhcp-authoritative --dhcp-leasefile=/tmp/skyctl-test.leases
   --log-dhcp`.
5. A phone (the owner's iPhone) joins `<ssid>`: note the lease line `dnsmasq` prints, the phone's address and that it shows no router;
   open `http://10.42.0.1:8080` and `http://<name>.local:8080` on the phone; check the phone still has the internet over mobile data;
   from the phone, the home router's address must not answer. `ip -s link show ap0` before and after a minute of live view for the
   throughput.
6. While the phone is joined: `iw dev wlan0 info` and `iw dev ap0 info` (same channel), `journalctl -k -f | grep -i brcmf` for firmware
   messages, and `sysctl net.ipv4.ip_forward` (must stay 0).
7. A channel change, if the router allows it: move the router's 2.4 GHz channel; note what `wlan0` and `ap0` do (does `ap0` drop, follow,
   or block the client?).
8. A reboot: confirm `ap0` is gone after it (the helper must recreate it); nothing else changed.
9. Clean up: stop `dnsmasq` (Ctrl-C), `sudo nmcli connection delete skyctl-test-ap`, `sudo iw dev ap0 del`,
   `sudo nmcli connection modify <client profile> 802-11-wireless.band ""`, `sudo nmcli connection up <client profile>`.

The results go into 3.2 and settle the hardware rows they cover.

### Rows for `docs/project/hardware-checklist.md` (added by the build PRs, not by this one)

- [ ] Any box (an x86 laptop with NetworkManager): join a network, fix its address, *Keep*; turn the hotspot on for 30 minutes and see it go back by itself; *Both* greyed "Raspberry Pi only".
- [ ] Pi 5, built-in radio only, dual mode (the AP and the client coexisting is measured, 2026-12-20; this row is what was not): a phone and an iPad JOIN the hotspot and open `http://10.42.0.1` while the box stays on the home Wi-Fi; then a night like that with a laptop on the home network; note every `brcmfmac` firmware message and the throughput of the live view.
- [ ] Dual mode, the router changing channel (or the client roaming): the hotspot follows within about 10 s and the phones rejoin; a move to a DFS channel leaves the client connected, the hotspot down and the reason in the status bar.
- [ ] Dual mode after a reboot: the helper recreates `ap0` and the hotspot comes back on the client's channel.
- [ ] The DFS message: client on a 5 GHz radar channel, *Both* is greyed with the sentence naming the channel; *Lock this network to 2.4 GHz* makes it available.
- [ ] The same on a Pi 4, and on Bookworm as well as trixie.
- [ ] Confirm window: apply a change that cuts the page's path, do not press Keep: the box goes back within the window plus 30 s. Again, and pull the power during the window: after the reboot the box is on the old settings and the page says it went back.
- [ ] No routing: an iPhone and an Android phone on the hotspot get `10.42.0.x` with no router and no DNS, open `http://10.42.0.1` and `<name>.local`, keep their mobile data for the internet, and reach nothing else (`ping` to the home router and to the internet fail from a laptop on the hotspot); same-radio dual mode works with our `dnsmasq` as it did with `shared`.
- [ ] Rescue hotspot: power the box where no known network exists: the hotspot appears within 2 minutes.
- [ ] iPhone Personal Hotspot: join it from the box, press *Always use this address here*, reboot: the box comes back on the same address and the iPhone and an iPad on that hotspot reach it by that address.
- [ ] mDNS on two interfaces: from a phone on the hotspot `<name>.local` resolves to `10.42.0.1`, from a laptop at home to the home address (avahi answers per interface).
- [ ] The ZWO AM3 over Bluetooth while the built-in radio runs dual mode with two clients: guiding pulses and slews keep their timing (`GET /api/debug/mount`).
- [ ] Country unset on a fresh Raspberry Pi OS: the hotspot is greyed with the reason; setting the country from the UI makes it available after the step the UI says.

## 10. Build plan (small serial PRs)

None touches `crates/server/src/engine*` (ADR 0068's window is respected: Wi-Fi is not the engine's).

1. **Helper crate and its tests**: `crates/wifi-helper/` (new). **Built** (PR 1; the packaging was folded into it, see 10.1).
2. **Packaging (done in PR 1)**: `packaging/skyctl-wifi@.service`, `packaging/skyctl-wifi-boot.service`, a `tmpfiles.d` line, the polkit rule in
   `packaging/skyctl-user` (`write_polkit_rules`), `packaging/postinst` (enable the boot unit), `scripts/build-deb.sh` (install the
   helper, `Depends: iw`), `packaging/skyctl-wifi-dhcp.service`, `scripts/test-skyctl-wifi.sh`, `.github/workflows/ci.yml` (one line
   in the docs and scripts job), `scripts/ci-scope.sh` and its tests. `skyctl-hotspot` stays until PR 4.
3. **Server**: `crates/server/src/wifi/` (`mod.rs`, `read.rs`, `helper.rs`, `sim.rs`, `routes.rs`, `tests.rs`), the router wiring,
   `crates/server/data/api-routes.json`, `docs/reference/openapi.json`, `crates/server/data/messages.en.json`, the audit kinds, the
   status field and its golden, `docs/reference/api.md`.
4. **Web (waits for the owner's go; another web agent is busy)**: `web/src/boxsettings/wifi/` (`section.tsx`, `WifiPage.tsx`, `api.ts`,
   registered like `boxsettings/remote`), `web/src/i18n/en.json` (and the other catalogs through the usual check),
   `web/src/components/StatusBar.tsx` (the trial and hotspot messages, the addresses list), the *Setup* row on More (the file that holds
   More's Setup group), `web/src/content/glossary.json` (Hotspot, Base station, Fixed address) and a tour step if wanted,
   `web/e2e/wifi.spec.ts`, `docs/guide/hotspot.md` (the UI and the ssh lines), the regenerated guide pages, and the retirement of
   `skyctl-hotspot` (section 8) in the same release.

### 10.1 As built (the helper crate, PR 1)

Where the build differs from the design above, and why:

- **State folder `/var/lib/skyctl-wifi/`**, not `/var/lib/skyctl/wifi/`: `/var/lib/skyctl` belongs to the app's account, which could rename a folder inside it
  and so feed the root helper a last known good of its own making. The new folder and its parent are root's; `state.json` and `config.json` are 0644 (no secret).
- **Verb names**: the instance is `confirm` (the design's word; the route says Keep). App verbs (in the polkit rule): `status`, `plan`, `apply`, `confirm`,
  `revert`, `scan`, `hotspot-on`, `hotspot-off`, `hotspot-extend`, `password`, `reveal`, `country`, `unblock`, `adopt`. System verbs (started by systemd, not
  in the rule): `boot`, `start`, `revert-timer`, `hotspot-expire`.
- **No `nmcli ... add` with a password**: the helper writes the keyfiles itself (atomic, 0600), so a password is in no command line, unit name or log; the helper also
  blanks every secret it knows from its own log lines and error details.
- **Two boot units**: `skyctl-wifi-boot.service` (before NetworkManager: the last-known-good check) and `skyctl-wifi-start.service` (after it: the hotspot that
  starts by itself and the rescue, which waits until 90 s of uptime and repeats after a rescue ends). Both do nothing until a hotspot has been made from the
  Settings page; the postinst only enables them, never starts them.
- **The DHCP server's files** (`dnsmasq.conf`, leases) are in `/run/skyctl-wifi-dhcp/`, root's, not in the app's request folder.
- **The old `hotspot.previous` file is not read** (the adoption reads the old profile itself and the confirm window keeps its file for the way back).
- **After the review of PR 846**: the answer file is given to the app's account on the open descriptor before the rename (never a path-based `chown`); in dual mode
  with the base station out of range the rescue puts the hotspot on the radio itself (profile `skyctl-hotspot-radio`); the rescue's transient timer is
  `skyctl-wifi-rescue` (a transient unit cannot take a packaged unit's name); the radio is found while it serves the hotspot (`iw` says `AP`) and on a Pi only the
  built-in radio is ever managed; a revert starts an earlier hotspot again through the hotspot's own path; the start unit is `Type=simple` and waits before the
  lock; `dnsmasq-base` and `nftables` are `Depends` (and a hotspot is refused with `tools_missing` before anything changes); the prerm runs the system verb
  `revert-files` (keyfiles only); `keyfile::set` inserts a missing key; the app can only label a revert `person`; `hotspot.channel` is not in the schema.
- **Packaging was done in the same PR as the crate** (the plan had it as PR 2): `packaging/skyctl-wifi*.service`, the rule and the tmpfiles file written by
  `skyctl-user --write-rules`, `scripts/test-skyctl-wifi.sh`. PR 2 is now the real-network checks of 9.1 and the hardware rows.

## 11. Risks

- **The real radio is partly verified**: the Pi 5 runs a client and an AP together on 2.4 GHz (3.2); a phone joining, our own
  `dnsmasq`, a channel change and a reboot are not (9.1).
- **Same-radio stability**: one channel for both jobs, a firmware crash reported on trixie, `ap0` to recreate. With no dongle there is
  no fallback hardware: if the built-in radio cannot hold dual mode for a night, the answer is switching (client or hotspot).
- **5 GHz base stations**: dual mode locks the client to 2.4 GHz, which is slower and shared with Bluetooth.
- **Bluetooth coexistence** on the built-in chip with a busy hotspot (the AM3 is Bluetooth): unmeasured.
- **A root helper that reads input** widens the attack surface compared with the remote helper; mitigated by the closed schema, the
  owner check, the tmpfs directory and the polkit rule naming the units; a request can do no more than the Admin route.
- **NetworkManager differences** (Bookworm 1.42, trixie 1.52, Ubuntu with netplan): the helper writes only keyfiles in
  `/etc/NetworkManager/system-connections`; anything else is read-only with its reason.
- **A fixed address chosen badly** can hide the box; mitigated by duplicate-address detection, the confirm window and the rescue hotspot.
- **iOS changes** to Personal Hotspot can change what works; the fixed address is the robust path.
- **No routing** means a phone on the hotspot has no internet through it; the page explains it, and a phone that drops a Wi-Fi
  without internet (some Android versions, if the person declines to stay connected) loses the box: a hardware row.
- **Our own `dnsmasq`** for the hotspot replaces NetworkManager's: one more unit to keep right (lease file, interface coming and going).

## 12. Decisions (the owner, 2026-12-20)

1. **Where**: a *Wi-Fi* section in Settings (the gear, ADR 0056) and one row in More's *Setup* group that opens it; nothing in the
   first-run setup yet.
2. *(Withdrawn: "a dongle hosts the hotspot". See 11.)*
3. **The rescue hotspot is on by default** once a hotspot exists: it starts when no connection is up 90 s after boot.
4. **The confirm window is 5 minutes** (2 and 10 under Advanced).
5. **During a recording** every Wi-Fi change is refused except *Keep*, *Go back*, *Turn off* and *Extend*.
6. **Admin only** for every change and for showing the hotspot password.
7. **No routing on the box**: a phone on the hotspot reaches only the box, not the internet and not the home network (no gateway and no
   DNS in its lease, our own `dnsmasq`, forwarding dropped; 3.3). The page explains the phone's *No Internet Connection*.
8. **The hotspot is 2.4 GHz by default**; 5 GHz where the radio and the country allow it; in dual mode it follows the network.
9. **WPA2 only** in the first build.
10. **`skyctl-hotspot` is retired**: removed in the release that ships the section (section 8); its profiles keep working through
    *Use this hotspot*.
11. **No external dongle**: no support, design, test or promise for a second Wi-Fi radio. The Pi's one built-in radio does both jobs on
    one channel; a second radio is listed read-only and never touched.
12. **The country** is set from the section, and the hotspot is greyed until it is set.
13. **No hidden network name.**
14. **A fixed address** has both controls: *Always use this address here* (freeze what the network gave) and typed fields.
15. **Dual mode ticks *Lock this network to 2.4 GHz* by default**, with the reason shown.
16. **No new command over ssh**: the helper's units through `sudo systemctl start skyctl-wifi@<verb>.service` and plain `nmcli`,
    documented in the guide.
17. **No "share the box's internet" switch**, now or later.

## Sources

- Raspberry Pi kernel issue 7092, AP+STA on a Pi 5 with NetworkManager (`iw ... type __ap`, the firmware crash on trixie):
  https://github.com/raspberrypi/linux/issues/7092
- `brcmfmac` interface combinations ("#STA <= 1, #AP <= 1, channels = 1, 2 total" without multi-BSS or P2P):
  https://patchwork.kernel.org/project/linux-wireless/patch/1440101168-2252-2-git-send-email-arend@broadcom.com/ ; a `brcmfmac`
  survey ending the multi-interface state: https://forum.openwrt.org/t/collect-information-about-wireless-features-from-supported-devices/218165/6
- One channel for both virtual interfaces on a Pi Zero W: https://forum.openwrt.org/t/raspberry-pi-zero-w-ap-sta-mode/34639
- NetworkManager and STA+AP on its stock path (balena forum): https://forums.balena.io/t/raspberry-pi3-as-ap-and-wifi-client-station/2519 ;
  the NetworkManager feature request: https://gitlab.freedesktop.org/NetworkManager/NetworkManager/-/issues/989
- NetworkManager 1.54's per-connection `ipv4.forwarding` (ignored for `shared`, which always forwards):
  https://networkmanager.dev/blog/networkmanager-1-54/ , https://issues.redhat.com/browse/RHEL-89582
- An empty router option makes an iPhone keep mobile data for the internet: https://developer.apple.com/forums/thread/692768 ; `dnsmasq`
  sending no gateway (`dhcp-option=3` with no value): https://lists.thekelleys.org.uk/pipermail/dnsmasq-discuss/2023q1/016885.html
- NetworkManager settings (`ipv4.method shared` gives 10.42.x.1/24, DHCP, DNS and NAT; `802-11-wireless.mac-address` matches the
  permanent MAC; `mode ap`; `band`; `hidden`; `key-mgmt` values incl. `sae`; `pmf`): https://networkmanager.dev/docs/api/latest/nm-settings-nmcli.html
- Shared mode's 10.42.0.1 default and its `dnsmasq`: https://bugs.launchpad.net/ubuntu/+source/network-manager/+bug/1098362 ,
  https://lists.gnome.org/archives/networkmanager-list/2017-September/msg00047.html
- Country code before Wi-Fi works on a fresh Pi (`raspi-config nonint do_wifi_country`): https://qiita.com/tsuzuki_takaaki/items/5ce1f2463b06ce21f844 ;
  hotspot with `nmcli` on Bookworm: https://www.jeffgeerling.com/blog/2023/nmcli-wifi-on-raspberry-pi-os-12-bookworm/
- Persistent naming by permanent MAC (systemd `.link`) and NetworkManager not renaming interfaces:
  https://manpages.debian.org/bookworm/udev/systemd.link.5.en.html , https://bugzilla.redhat.com/show_bug.cgi?id=1851279
- iPhone Personal Hotspot and local traffic (multicast since iOS 18, Apple's "STA-to-Internet" statement):
  https://developer.apple.com/forums/thread/773086
