# Checklist: two computers on one page (the fleet)

For a night with the Raspberry Pi and the ASIAIR Plus (CM4) on SkyCtl OS. It serves items H1 to H6 and F4 of the [fleet plan](fleet-plan-2026-12-31.md). Tick what you did and write what you saw next to it. An item that passes goes to its issue as a comment; an item that fails becomes a bug with the time and the logs (Settings, Help and records).

Below, **home** is the computer whose page you use and **other** is the second one. Suggested: the CM4 is home, the Pi is other. Nothing here has been tried on real computers before.

## Safety first

- **Nothing in this list moves a mount unless you choose it.** Watching, pairing, revoking, restarting and unplugging send no move.
- **What can move a mount:** *Start {name}'s night*, *Resume* and *Skip* in Manage (the other computer's mount goes to the night's targets, and may unpark). *Stop motion* stops it.
- To do the Manage checks with nothing moving, choose the **simulator** camera and mount on the other computer (its own page, Equipment) first. With the real mount, set it up as for a session, cables clear, and stay by it.
- In daylight the Sun guard applies on each computer: a target near the Sun is refused there.

## Before you start

- [ ] Both computers run the **same version**, from main of 2026-12-31 or later (status bar). If that build still has the fleet switch, add `SKYCTL_FLEET=1` to `/etc/default/skyctl` on **both** and restart them.
- [ ] Home is in **Deep sky** mode (Settings, Box): All scopes is on the Deep sky screen. If Deep sky is not offered, add `SKYCTL_DEEPSKY=1` to `/etc/default/skyctl` and restart. For the Manage checks, put other in Deep sky mode too.
- [ ] Other has a **password** (Settings, Security).
- [ ] **One network.** Either both on the same router (cable or Wi-Fi), or the field way: home's hotspot on; on other, Settings, Wi-Fi, **Join another computer's hotspot**, pick home's (`SkyCtl-...`), its password, **Apply**; join that hotspot with the tablet, open `http://<other>.local` and press **Keep** before the countdown ends. Note which way you used.
- [ ] **Open home's page at one address and keep it all night**, for example `http://<home>.local`. The keys belong to that address: `:8080`, the IP or `10.42.0.1` is another page with no keys.

## Pair

- [ ] On home: the rig name (top left), **All scopes**, **Add a scope**. Other is in the list (needs `avahi-utils`), or type `http://<other>.local`. The page reloads once.
- [ ] On other (its own page, another tab or device): Settings, Security, **Add a device**. Choose **Another computer's page: watch** (Watch) first. Type its 6 digits on home, **Pair**.
- [ ] Later, for Manage: pair again with **Another computer's page: watch and run its nights**.
- **Watch** shows state, last picture and alerts. **Manage** also plans and runs other's nights (Start, Pause, Skip, End, Abort, Stop motion), never moves by hand, settings or files.
- **Passed when:** the list showed other (or the address worked), the code paired at the first try, and other's card appears with *Watch* or *Manage*.

## The checks

1. **Glance cards** (All scopes). [ ] Other's card: state word, camera, sensor, drive free, guiding when it guides, alerts. **Pass:** the values match other's own page within a few seconds.
2. **Snapshot.** [ ] With other's camera taking pictures, its card shows the last picture and its age. **Pass:** it changes within about 15 s of a new frame.
3. **Switcher.** [ ] The rig name lists both scopes with their state and right; choose other. **Pass:** with Watch it offers *Open*; with Manage the page reloads on other with the chip *on {name} · Manage*; tapping the chip comes back.
4. **Open.** [ ] *Open {name}* from the card. **Pass:** other's own page opens (it may ask its sign-in) and *Back to All scopes* returns home.
5. **Manage: plan.** [ ] On other via Manage: Targets, *Add to {name}'s night*, then Night. **Pass:** the plan appears on other's own page too; Equipment and Logs are greyed with *Open*.
6. **Manage: start** (moves other's mount, see Safety). [ ] *Start {name}'s night*: the question names other and says it stays on at the end. **Pass:** the night runs on other; its run bar says *Started from {home}'s page*.
7. **Manage: pause, then abort.** [ ] Pause, Resume, then Abort from home. **Pass:** each acts on other within a few seconds, and other's journal lists them.
8. **Monitor side by side** (a laptop-sized window). [ ] Both panes, each with its own buttons. **Pass:** Stop motion in other's pane stops other only.
9. **Revoke.** [ ] On other: Settings, Security, revoke the key. **Pass:** home's card turns *Key ended* within a minute, Start and Stop motion are greyed, and *Pair this browser* works again.
10. **Restart one computer.** [ ] Restart other (Settings, Power, or unplug it if nothing runs). **Pass:** the card says *Trying again in 1 s, 2, 5, 15, 30, 60*, then *Stopped trying*; *Reconnect* brings it back once other is up; *Keep trying* keeps it trying every 60 s.
11. **Unplug the network.** [ ] Pull other's cable or switch off its Wi-Fi for 2 minutes, then back. **Pass:** as in 10; nothing on other stops because home lost it (a running night goes on).
12. **The phone's Scopes tab.** [ ] On a phone open home's page (same address), **Scopes**. **Pass:** both scopes, by need; *Open* goes to other's phone screen.
13. **Safari on iPhone and iPad.** [ ] Repeat 1, 2, 3 and 9 in Safari. **Pass:** the same as in Chrome; note anything slow and any *Pair this browser* that appears without a reason.
14. **Optional, Tailscale.** [ ] Open home at its `https://...ts.net` name, add other by its `https` tailnet name, pair. **Pass:** the card works; a plain `http` address is refused with a sentence that says why.
15. **Optional, Chrome on a laptop.** [ ] Open home in Chrome. **Pass:** no prompt about the local network, or note its words.

## What to note down

- The way the computers shared a network (router or hotspot) and the address you opened.
- For each check: pass, fail, or not done, and the time of anything odd.
- How long the cards took to show a change on other, and the round trip if you looked.
- Any prompt from the browser (Safari or Chrome), any reload that lost the keys.
- After the night: save both computers' logs (Settings, Help and records) for the debrief.
