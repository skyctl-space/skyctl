# SkyCtl

![The disc lane and the prominence lane of one recording cycle](img/real/disc-and-prominence.jpg)

*One cycle of a prominence recording, straight from a SkyCtl session in H-alpha (colour added for display): the disc lane (left) and the long-exposure lane with the coronagraph mask (right).*

SkyCtl is headless solar and planetary imaging for a Raspberry Pi or an x86-64 Linux computer (a mini PC, a laptop, a virtual machine) (planetary includes the Moon; the Sun is the best-supported target). There is also a [Windows app](guide/windows.md), tried on Windows with only two cameras and one mount on one PC. There is a [macOS app](guide/macos.md) for Apple silicon Macs too. SkyCtl runs next to your telescope and you control it from the web browser on your phone: live view, Go to the Sun, Moon or a planet, tracking and guiding, and recording in SER, FITS or PNG.

!!! note "Formerly RustFlare" <!-- rustflare-legacy -->
    SkyCtl was called RustFlare up to version 0.24. If you installed the old package, [Moving from RustFlare](guide/updating.md#coming-from-rustflare-024-or-older) says what to do once; your settings and recordings are kept. The project's new home on GitHub is the `skyctl-space` organization. GitHub redirects the old repository address, but the old manual address (`ddompe.github.io/rustflare`) stops working after the move: update a bookmark to the address of this manual. <!-- rustflare-legacy -->

This site has three parts.

## 1. User guide

For the person using the app at the telescope. Task by task, in plain language. The screenshots on the tab pages are from 2026-11-21 and are older than the text.

- [Getting started](guide/getting-started.md): install on the Pi and connect from the phone
- [A Linux computer, a mini PC, a laptop or a virtual machine](guide/linux-computer.md): what differs from a Pi
- [SkyCtl on Windows](guide/windows.md): installing it, and what is and is not supported
- [SkyCtl on macOS](guide/macos.md): the same for Apple silicon Macs
- [What it does](guide/features.md): the full list of features
- [The screen](guide/screen.md): the live view, the rail, the vitals strip, overlays, the Start strip and **Hide controls**
- [The first minutes (setup)](guide/first-run.md), the [guided walkthrough](guide/walkthrough.md) and the [glossary](guide/glossary.md)
- The tabs: [Camera](guide/camera.md), [Focus](guide/camera.md#focus-assist), [Aim](guide/aim.md), [Track](guide/track.md), [Record](guide/record.md), [More](guide/more.md), and [Settings](guide/settings.md) behind the gear in the header
- [What are you imaging (profiles)](guide/profiles.md): Sun, Moon, planets
- [After each burst](guide/recording-modes.md) and [Stacking](guide/stacking.md): video, stacks, or both
- [Setting up the Pi](guide/pi-setup.md): the capture drive, memory, services
- [Installation guide](guide/install.md): from a blank card to the screen on your phone
- [Phone setup](guide/phone-setup.md): add the Home Screen app and the phone's location
- [The remote control apps](guide/remote-control-apps.md): the iPhone, iPad and Android apps (beta)
- [Passwords, devices and who can do what](guide/passwords-and-devices.md)
- [The Secure address](guide/secure-address.md) (a trusted https name) and [Remote access with Tailscale](guide/remote-access.md)
- [SkyCtl in Claude](guide/claude.md): ask Claude about your telescope, and its [privacy policy](guide/claude-privacy.md)
- [Field networking](guide/hotspot.md): the Pi as a Wi-Fi hotspot
- [The sky](guide/sky.md) (search and the object card), [Plate solving](guide/plate-solving.md) and [Deep sky](guide/deep-sky.md) (map, Sequence, Monitor)
- [Updating](guide/updating.md)
- [Troubleshooting and FAQ](guide/troubleshooting.md) and [Sending us diagnostics](guide/sending-diagnostics.md)

## 2. Reference

Look-up material: what hardware works, what the files contain, settings and numbers.

- [Hardware](reference/hardware.md): supported cameras, mounts and focusers
- [Capture formats and storage](reference/capture-formats.md), [File formats](reference/file-formats.md)
- [Device images](reference/device-images.md): the photos in the device catalog
- [Tracking and guiding concepts](reference/tracking-and-guiding.md)
- [Configuration](reference/configuration.md): settings and environment files
- [HTTP API](reference/api.md), [Debugging and logs](reference/debugging.md), [Monitoring and debugging with an agent](reference/agents.md)
- [How accurate the eclipse times are](reference/eclipse-accuracy.md)
- [Performance](reference/performance.md)

## 3. Developer and project

For people working on SkyCtl itself. You do not need any of this to use it.

- [Architecture](project/architecture.md), [Development guide](project/development.md)
- [Decisions (ADRs)](adr/README.md)
- [ZWO mount Bluetooth protocol notes](project/zwo-ble-protocol.md)
- [Roadmap and status](project/roadmap.md), [Next-round plan](project/next-round.md)
- [Hardware verification checklist](project/hardware-checklist.md)
- [Performance audit](project/performance-audit.md), [UI review](project/ui-review.md)
- [Maintainer setup of the apt repository](project/apt-repository.md)
- [Brand](project/brand.md)
