# The box at 1.0: what is verified, what is left, and when it is done

The plan to finish and verify the **box products** for 1.0 on real hardware: SkyCtl OS on a Raspberry Pi 4, a Raspberry Pi 5 and the ZWO ASIAIR Plus with the CM4 board. The goal is not regression automation; it is that every claim the images, the Imager and the box settings make has been seen on a real unit once, written down, and that we know when we are done. The SkyCtl app's own 1.0 (the Sun workflow) is in the [plan to 1.0](plan-1.0.md); this page is its box side.

**Written:** 2026-12-29, from the repositories' main branches, their open issues and pull requests, the releases Nightbase v0.1.0-beta.3, SkyCtl OS v0.1.0-beta.3 and SkyCtl 1.0.0-beta4, and the owner's tests of 2026-12-29. Each item is a GitHub issue in the repository that owns the fix, in that repository's milestone **1.0**; a device check carries the label `hardware-verification`.

## The products

| Product | Repository | What it is | Latest release |
|---|---|---|---|
| Nightbase | [skyctl-space/nightbase](https://github.com/skyctl-space/nightbase) | The base image: Raspberry Pi OS Lite (Debian 13) with the board support: the 12 V ports, the buzzer, the radios, the data partition, the automount of cards and sticks, the root-owner check, the first-boot seed | v0.1.0-beta.7 is the current release ([releases](https://github.com/skyctl-space/nightbase/releases)); beta.1 to beta.6 were deleted on 2027-01-02 |
| SkyCtl OS | [skyctl-space/skyctl-os](https://github.com/skyctl-space/skyctl-os) | SkyCtl layered on Nightbase: one image per box (`asiair-plus-cm4`, `raspberry-pi`) | v0.1.0-beta.7 is the current release ([releases](https://github.com/skyctl-space/skyctl-os/releases)), on Nightbase beta.7; beta.1 to beta.6 were deleted on 2027-01-02 |
| SkyCtl Imager | [skyctl-space/skyctl-imager](https://github.com/skyctl-space/skyctl-imager) | The command line and the window that write the images: the CM4's eMMC through rpiboot, a Pi's card, the library of backups and firmware per unit | none yet |
| The box parts of SkyCtl | [skyctl-space/skyctl](https://github.com/skyctl-space/skyctl) | Wi-Fi and hotspot ([ADR 0081](../adr/0081-the-box-manages-its-wi-fi-through-a-root-helper-with-confirm-or-revert.md)), Power and Computer settings ([#1283](https://github.com/skyctl-space/skyctl/pull/1283)), updates and going back ([ADR 0098](../adr/0098-updates-go-back-pin-and-notes-from-the-app.md)), eject and the drives Nightbase mounts ([#1269](https://github.com/skyctl-space/skyctl/pull/1269)) | 1.0.0-beta4 |

**Out of 1.0:** the ASIAIR Plus with the RK3568 board. Its image has never booted and the Imager's path for it is flash only, with no way back to the factory system; it stays analysis only, with no jailbreak, ever, and Maskrom used only by the `rescue` command. The owner decided on 2026-12-29 to hide it in the Imager until it is tested (D3).

## What is done, with evidence

### ASIAIR Plus (CM4)

| What | Seen | Evidence |
|---|---|---|
| The Imager backs up the factory system, writes the image and reads it back (macOS, a build of main) | SkyCtl OS beta.1, 2026-12-29: a 31.3 GB factory backup in about 21 min over USB 2, checked; 7.3 GB written and read back | [field test of 2026-12-29](https://github.com/skyctl-space/skyctl-os/blob/main/docs/field-tests/2026-12-29-cm4-beta1.md) |
| The box boots, SkyCtl runs, and answers on port 80 and 8080 | beta.1: answered 1 min 52 s after power-on; `ss -ltn` showed both ports | same |
| The factory system restored from the library earlier booted and took the maker's update | before the beta.1 flash | same |
| USB 3 at 5 Gb/s with the firmware from the unit's own backup; a ZWO camera captures | beta.1 and beta.2; 1000-frame bursts of an ASI462MM recorded on the box | same; [stacker benchmark on a CM4](stacker-cm4-bench-2026-12-29.md) |
| The data partition grows to about 22.6 GB (`/srv/data`) | beta.1 | field test |
| Bluetooth scan finds a ZWO AM3 (not connected) | beta.2, the owner's test of 2026-12-29 | owner's notes |
| The Wi-Fi radio is up; SkyCtl's Wi-Fi works once its request folder exists | beta.2, folder made by hand; fixed in beta.3 ([#1267](https://github.com/skyctl-space/skyctl/pull/1267)) | owner's notes; SkyCtl OS beta.2 warning |
| SD card slot read and write | beta.2: 12.5 MB/s write on a V10 card; the eMMC about 60 MB/s | owner's notes |
| The buzzer pin (GPIO 19), its type (passive) and the tone (1900 Hz) | by hand with a test script, 2026-12-29 | Nightbase [buzzer.md](https://github.com/skyctl-space/nightbase/blob/main/docs/buzzer.md) |
| The stacker on the CM4 | 2026-12-29, idle box, no throttling | [stacker benchmark](stacker-cm4-bench-2026-12-29.md) |

**What broke, and is fixed but not yet run on a unit:** beta.1's password never worked (a 22-character salt; Imager [#32](https://github.com/skyctl-space/skyctl-imager/pull/32)); Wi-Fi soft-blocked by rfkill (Nightbase [#13](https://github.com/skyctl-space/nightbase/pull/13), [#15](https://github.com/skyctl-space/nightbase/pull/15); SkyCtl [#1260](https://github.com/skyctl-space/skyctl/pull/1260), open); a GPT warning on every boot (Nightbase [#12](https://github.com/skyctl-space/nightbase/pull/12)); beta.2 left `/`, `/etc` and SkyCtl's drop-in owned by the login user, so that user could become root, and SkyCtl's Wi-Fi settings failed (SkyCtl OS [#13](https://github.com/skyctl-space/skyctl-os/pull/13), Nightbase [#19](https://github.com/skyctl-space/nightbase/pull/19); **do not use beta.2**).

### Raspberry Pi 5 and Pi 4

Nothing of SkyCtl OS or Nightbase has run on a Pi. What has: SkyCtl itself on the owner's Pi 5 rig on Raspberry Pi OS, including the Wi-Fi hotspot and the home network as a client (2026-12-21, [hardware checklist](hardware-checklist.md)). The owner's Pi 5 is not to be reflashed without his word; the plan uses a spare card in it (D1, decided).

## What is left to build before 1.0

| What | Where | Issue or pull request |
|---|---|---|
| The rfkill fix in SkyCtl's Wi-Fi helper | skyctl | [#1260](https://github.com/skyctl-space/skyctl/pull/1260) (open) |
| The antenna verbs `nightbase-box antenna internal\|external` (SkyCtl greys the choice until they exist) | nightbase | [nightbase#27](https://github.com/skyctl-space/nightbase/issues/27) |
| Updates, going back, pin and the automatic way back: slices 2 to 5 of ADR 0098 (slice 1 is [#1285](https://github.com/skyctl-space/skyctl/pull/1285)) | skyctl | ADR 0098; checked by [#1290](https://github.com/skyctl-space/skyctl/issues/1290) |
| SkyCtl OS's own version in Settings > Computer | skyctl | [#1291](https://github.com/skyctl-space/skyctl/issues/1291) (closed 2026-12-30, merged as [#1292](https://github.com/skyctl-space/skyctl/pull/1292)) |
| The Imager's first release, with the window installers for macOS, Windows and Linux | skyctl-imager | [imager#40](https://github.com/skyctl-space/skyctl-imager/issues/40) |
| Signed image manifests, Ed25519 (D4, decided; the owner adds the key) | skyctl-imager, nightbase, skyctl-os | [imager#42](https://github.com/skyctl-space/skyctl-imager/issues/42) |
| The docs and `verified_on_hardware` say what ran | nightbase, skyctl-imager | [nightbase#28](https://github.com/skyctl-space/nightbase/issues/28), [imager#41](https://github.com/skyctl-space/skyctl-imager/issues/41) |
| The RK3568 hidden in the Imager (D3) | skyctl-imager | [imager#43](https://github.com/skyctl-space/skyctl-imager/issues/43) |
| 1.0.0 releases of Nightbase, SkyCtl OS and the Imager, together with SkyCtl 1.0.0 (D5) | all four | [skyctl-os#20](https://github.com/skyctl-space/skyctl-os/issues/20) is the acceptance run |

## What is to verify, per board

Who does what: **hands** means the owner at the box (shorting the pads, LEDs in the sockets, plugging cards, a phone); **SSH** means the agent, over SSH or the API once the box is up on the network and the owner has said so (no SSH to any box without his word, and never to the owner's Pi 5 rig).

### ASIAIR Plus (CM4)

| Issue | What | Passes when | Who |
|---|---|---|---|
| [imager#35](https://github.com/skyctl-space/skyctl-imager/issues/35) | Flash from macOS with the library flow, a second flash, Verify | backup, write and read back check; the password works | hands |
| [skyctl-os#16](https://github.com/skyctl-space/skyctl-os/issues/16) | First boot: login and sudo, `http://<name>.local`, captures on `/srv/data`, three reboots | all hold; a field-test report | SSH, a phone |
| [nightbase#26](https://github.com/skyctl-space/nightbase/issues/26) | Every boot: data partition, backup GPT, root-owned system folders, seed, time to answer | no GPT warning, about 2 min per boot | SSH |
| [nightbase#24](https://github.com/skyctl-space/nightbase/issues/24) | Radios at boot (also on the Pi 5) | Wi-Fi unblocked with a country, Bluetooth powered, every boot | SSH |
| [nightbase#23](https://github.com/skyctl-space/nightbase/issues/23) | The buzzer: one ready beep, the error beep, off | one beep when SkyCtl answers | hands (ears), SSH |
| [nightbase#21](https://github.com/skyctl-space/nightbase/issues/21) | The 12 V ports: which socket is which, on, off, dimming, off from power-on | no port ever on at power-on; names in `box.json` | hands (LEDs), SSH |
| [nightbase#22](https://github.com/skyctl-space/nightbase/issues/22) | Does a port stay on after poweroff, and through a reboot | measured and written down | hands (LEDs), SSH |
| [skyctl#1288](https://github.com/skyctl-space/skyctl/issues/1288) | Power and Computer from the app: ports, Shut down with ports off first, Restart, refusals | each step holds | hands (LEDs) |
| [skyctl#1287](https://github.com/skyctl-space/skyctl/issues/1287) | Wi-Fi end to end: scan, join, hotspot, two phones, Keep or Go back | as the guide says, no terminal | hands (two phones) |
| [nightbase#27](https://github.com/skyctl-space/nightbase/issues/27) | The antenna choice (after it is built) | survives a restart; one line in the file | hands, SSH |
| [nightbase#25](https://github.com/skyctl-space/nightbase/issues/25) | Cards and sticks mounted when plugged in | each at `/media/astro/<label>`, speeds written down | hands (plugging), SSH |
| [skyctl#1289](https://github.com/skyctl-space/skyctl/issues/1289) | Eject and record to the SD card and USB drives | no terminal needed | hands |
| [skyctl-os#17](https://github.com/skyctl-space/skyctl-os/issues/17) | A capture session: USB 3 camera and drive at once, the AM3 over Bluetooth and USB | 0 dropped, no `usb_trouble`, no throttling | hands (camera, mount), SSH |
| [skyctl#1290](https://github.com/skyctl-space/skyctl/issues/1290) | Updates: install, go back with settings, pin, the automatic way back | as ADR 0098 says; never half updated | SSH, hands (power cut) |
| [imager#37](https://github.com/skyctl-space/skyctl-imager/issues/37), [imager#38](https://github.com/skyctl-space/skyctl-imager/issues/38) | Flash from Windows and from Linux | backup and flash check, the box boots | hands |
| [imager#36](https://github.com/skyctl-space/skyctl-imager/issues/36) | Restore the factory system from the library backup | the factory system boots | hands |
| [skyctl-os#20](https://github.com/skyctl-space/skyctl-os/issues/20) | The 1.0 release candidate, the short list | every line, with the published files | hands, SSH |

### Raspberry Pi 5

| Issue | What | Passes when | Who |
|---|---|---|---|
| [imager#39](https://github.com/skyctl-space/skyctl-imager/issues/39) | Write a card from macOS, Windows and Linux | the card boots; the system disk is never offered | hands |
| [skyctl-os#18](https://github.com/skyctl-space/skyctl-os/issues/18) | SkyCtl OS on a card: first boot to a recording | GPT boots, data grows, Wi-Fi, a burst, an eject, Restart, Shut down | hands (card swap), SSH |
| [nightbase#24](https://github.com/skyctl-space/nightbase/issues/24) | Radios at boot | as on the CM4 | SSH |
| [skyctl#1288](https://github.com/skyctl-space/skyctl/issues/1288), step 6 | Computer on the owner's Pi 5 (Raspberry Pi OS), only on his word | no antenna, Restart works | hands |
| [skyctl-os#20](https://github.com/skyctl-space/skyctl-os/issues/20) | The release candidate | as on the CM4 | hands, SSH |

### Raspberry Pi 4

| Issue | What | Passes when | Who |
|---|---|---|---|
| [skyctl-os#19](https://github.com/skyctl-space/skyctl-os/issues/19) | SkyCtl OS on a card (needs a Pi 4), the EEPROM's GPT boot | boots and records, or labelled "not tried" (D2) | hands |

## The sessions at home

About an hour each, in this order, so that one flash serves as many checks as possible. Sessions 1 to 4 run on one flash of the CM4; reflash only when a fix needs it. Each session ends with a short field-test report in `skyctl-os/docs/field-tests/` and a comment with the evidence on each issue.

| # | Session | Box | Issues | The owner's hands | Over SSH, once the box is up |
|---|---|---|---|---|---|
| 1 | **Flash and first boot** | CM4, a Mac, Ethernet | [imager#35](https://github.com/skyctl-space/skyctl-imager/issues/35), [skyctl-os#16](https://github.com/skyctl-space/skyctl-os/issues/16), [nightbase#26](https://github.com/skyctl-space/nightbase/issues/26), [nightbase#24](https://github.com/skyctl-space/nightbase/issues/24), [nightbase#23](https://github.com/skyctl-space/nightbase/issues/23) | open the case and short the pads, the Imager window, power cycles, listen for the beep, open the page on a phone | boot times, partitions, GPT, owners, radios, ports 80 and 8080, the beep commands |
| 2 | **Power** | CM4, LEDs in the four sockets | [nightbase#21](https://github.com/skyctl-space/nightbase/issues/21), [nightbase#22](https://github.com/skyctl-space/nightbase/issues/22), [skyctl#1288](https://github.com/skyctl-space/skyctl/issues/1288) | watch the LEDs from power-on, after poweroff and through a reboot; press Shut down and Restart in the app | `nightbase-power` commands, `power.toml`, the API refusals during a recording |
| 3 | **Wi-Fi** | CM4, Ethernet as the way back, two phones | [skyctl#1287](https://github.com/skyctl-space/skyctl/issues/1287), [nightbase#27](https://github.com/skyctl-space/nightbase/issues/27) (if built) | the Settings page, the phones on the hotspot, pull the Ethernet cable | `nmcli`, the helper's journal, the antenna file |
| 4 | **Drives and a capture** | CM4, a fast SD card, USB sticks, a USB 3 drive, a camera, the AM3 | [nightbase#25](https://github.com/skyctl-space/nightbase/issues/25), [skyctl#1289](https://github.com/skyctl-space/skyctl/issues/1289), [skyctl-os#17](https://github.com/skyctl-space/skyctl-os/issues/17) | plug and pull the cards and sticks, connect the camera and the mount (by day, caps on) | mounts, write speeds, events, drops, temperature |
| 5 | **Raspberry Pi 5 on a spare card** | Pi 5, a card reader on the Mac | [imager#39](https://github.com/skyctl-space/skyctl-imager/issues/39) (macOS), [skyctl-os#18](https://github.com/skyctl-space/skyctl-os/issues/18), [nightbase#24](https://github.com/skyctl-space/nightbase/issues/24) | write the card, swap it into the Pi 5 (its own drive set aside, D1), a camera, a stick | first boot, radios, the page, Restart and Shut down |
| 6 | **The Imager on Windows and Linux** | CM4, a Windows PC, a Linux computer, a card reader | [imager#37](https://github.com/skyctl-space/skyctl-imager/issues/37), [imager#38](https://github.com/skyctl-space/skyctl-imager/issues/38), [imager#39](https://github.com/skyctl-space/skyctl-imager/issues/39) (Windows, Linux) | the pads, the driver install, the window on each computer | the quick first-boot list after each flash |
| 7 | **Updates and going back** (after ADR 0098 slices 2 to 5) | CM4 only | [skyctl#1290](https://github.com/skyctl-space/skyctl/issues/1290) | unplug the network for the offline way back; one power cut during an install | `apt-mark showhold`, the helper's progress file, the history |
| 8 | **The way back and the release candidate** | CM4, Pi 5's spare card | [imager#36](https://github.com/skyctl-space/skyctl-imager/issues/36), then [skyctl-os#20](https://github.com/skyctl-space/skyctl-os/issues/20) | restore the factory system and see it boot, then flash the release candidate on both boards | the short list on both |
| 9 | **Raspberry Pi 4**, whenever one is at hand | Pi 4 | [skyctl-os#19](https://github.com/skyctl-space/skyctl-os/issues/19) | the card, a camera | first boot, the EEPROM version |

Passwordless `sudo` set up by hand on the test box for testing goes away with each flash; the seed's SSH key (or the `ssh_authorized_keys` file on the boot partition) is the way in for the SSH checks.

## 1.0 is done when

1. **Nightbase 1.0.0, SkyCtl OS 1.0.0 and SkyCtl Imager 1.0.0 are released** from tags, with `SHA256SUMS`, together with SkyCtl 1.0.0 (D5); the Imager release has the command-line archives and the window installers for macOS, Windows and Linux.
2. **The CM4 passed Sessions 1 to 4 and 7** on one image, and the release candidate passed its short list ([skyctl-os#20](https://github.com/skyctl-space/skyctl-os/issues/20)) with the very files that are published.
3. **The way back works:** the factory system of the CM4 was restored from the library backup and booted ([imager#36](https://github.com/skyctl-space/skyctl-imager/issues/36)), and SkyCtl went back to an earlier version with its settings, offline, on a SkyCtl OS box ([skyctl#1290](https://github.com/skyctl-space/skyctl/issues/1290)).
4. **The Pi 5 passed Session 5** and the release candidate's list.
5. **The Pi 4 passed Session 9, or** the release notes and the manual say it is not tried on real hardware (D2).
6. **The Imager wrote the CM4 from macOS and from at least one of Windows and Linux, and a Pi card from all three**; any system that was not tried is said in its release notes.
7. **The 12 V ports are mapped to the sockets and the poweroff behaviour is measured and written down.**
8. **The docs say what ran:** no "never booted" line for a booted box, `verified_on_hardware` true where the checks passed (so SkyCtl stops saying "not checked on a real unit"), and a field-test report per session.
9. **No open issue in the 1.0 milestones of nightbase, skyctl-os and skyctl-imager**, and none of the box issues of skyctl's 1.0 milestone; what is left out is listed as a known limitation (the RK3568, hidden in the Imager).
10. **The manifests are signed (D4) and the RK3568 is hidden in the Imager (D3)**; the StellaVita box is tested on a unit, or hidden or marked "not tried" (D7).

## Decisions (the owner, 2026-12-29)

| # | Question | Decided |
|---|---|---|
| D1 | How to test the Raspberry Pi image without reflashing the Pi 5 rig | A **spare card in the rig's Pi 5**: on a day without a session the owner swaps the card; the rig's own card and drive stay untouched. |
| D2 | Is the Pi 4 a 1.0 board? | Only if a Pi 4 is at hand before the release; otherwise it ships labelled "not tried on real hardware". |
| D3 | The RK3568 ASIAIR Plus | **Hidden in the Imager until it is tested**: not offered at all, not even as experimental ([imager#43](https://github.com/skyctl-space/skyctl-imager/issues/43)). |
| D4 | Signed image manifests ([imager#42](https://github.com/skyctl-space/skyctl-imager/issues/42)) | **Yes, Ed25519**: the private key is a release secret in both image repositories (nightbase, skyctl-os), which sign the manifests; the public key is built into the Imager. The owner creates the key and adds the secret himself; no agent generates or handles the private key. |
| D5 | Version numbers | **One 1.0 day**: SkyCtl OS 1.0.0 is SkyCtl 1.0.0 on Nightbase 1.0.0, released together with Imager 1.0.0. |
| D6 | The box issues in skyctl's milestone *1.0* | They stay there; the app's Sun gate [#129](https://github.com/skyctl-space/skyctl/issues/129) is unchanged. |
| D7 | The original ToupTek StellaVita (CM4), becoming the Nightbase box `touptek-stellavita-cm4` (built by another agent, marked not verified) | **Part of 1.0 only if a unit is tested**; otherwise it ships hidden or marked "not tried on real hardware". |


## Issues

| Repository | Issues (milestone 1.0) |
|---|---|
| nightbase | [#21](https://github.com/skyctl-space/nightbase/issues/21) ports, [#22](https://github.com/skyctl-space/nightbase/issues/22) ports after poweroff, [#23](https://github.com/skyctl-space/nightbase/issues/23) buzzer, [#24](https://github.com/skyctl-space/nightbase/issues/24) radios, [#25](https://github.com/skyctl-space/nightbase/issues/25) cards and sticks, [#26](https://github.com/skyctl-space/nightbase/issues/26) every boot, [#27](https://github.com/skyctl-space/nightbase/issues/27) antenna verbs, [#28](https://github.com/skyctl-space/nightbase/issues/28) docs and `verified_on_hardware` |
| skyctl-os | [#16](https://github.com/skyctl-space/skyctl-os/issues/16) CM4 first boot, [#17](https://github.com/skyctl-space/skyctl-os/issues/17) CM4 capture session, [#18](https://github.com/skyctl-space/skyctl-os/issues/18) Pi 5, [#19](https://github.com/skyctl-space/skyctl-os/issues/19) Pi 4, [#20](https://github.com/skyctl-space/skyctl-os/issues/20) release candidate |
| skyctl-imager | [#35](https://github.com/skyctl-space/skyctl-imager/issues/35) CM4 from macOS, [#36](https://github.com/skyctl-space/skyctl-imager/issues/36) factory restore, [#37](https://github.com/skyctl-space/skyctl-imager/issues/37) Windows, [#38](https://github.com/skyctl-space/skyctl-imager/issues/38) Linux, [#39](https://github.com/skyctl-space/skyctl-imager/issues/39) Pi cards, [#40](https://github.com/skyctl-space/skyctl-imager/issues/40) first release, [#41](https://github.com/skyctl-space/skyctl-imager/issues/41) README, [#42](https://github.com/skyctl-space/skyctl-imager/issues/42) signatures, [#43](https://github.com/skyctl-space/skyctl-imager/issues/43) hide the RK3568 |
| skyctl | [#1287](https://github.com/skyctl-space/skyctl/issues/1287) Wi-Fi, [#1288](https://github.com/skyctl-space/skyctl/issues/1288) Power and Computer, [#1289](https://github.com/skyctl-space/skyctl/issues/1289) eject, [#1290](https://github.com/skyctl-space/skyctl/issues/1290) updates, [#1291](https://github.com/skyctl-space/skyctl/issues/1291) SkyCtl OS version; open pull requests [#1260](https://github.com/skyctl-space/skyctl/pull/1260) and [#1285](https://github.com/skyctl-space/skyctl/pull/1285) |

Keep this page current after each session: tick the rows in *What is done*, move the evidence there, and update the issue list.
