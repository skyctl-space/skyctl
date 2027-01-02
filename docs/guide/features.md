# What it does

SkyCtl is a small observatory computer for the Sun, the Moon and the planets. It runs on a Raspberry Pi or an x86-64 Linux computer at the telescope (there are also apps for [Windows](windows.md) and [macOS](macos.md), which lack some of what is below), and you use it from the browser of a phone, tablet or computer. This page lists what it does, in groups, with a link to the page that explains each one. Which cameras, mounts and focusers it drives is on the [Hardware](../reference/hardware.md) page; what has been tried on real equipment is in the [hardware checklist](../project/hardware-checklist.md). The [tour of the screen](screen.md) shows where everything is.

## Aim the telescope

- **Go to the Sun, the Moon or a planet (Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune).** It works out where the target is from your site and the computer's clock, slews there and switches on tracking at the solar, lunar or star rate. [Aim](aim.md#go-to-sun)
- **Slew pad, home and sync.** Move by hand with the speeds the mount offers, send the mount home, and tell it where it really points. If the page loses its connection while a button is held, the mount stops by itself within about a second. [Aim](aim.md#move-by-hand)
- **Find my mount, time and place.** SkyCtl asks each serial port which mount answers, and reads and sets the mount's clock and site. [Aim](aim.md#connect-the-mount)
- **Learned pointing offset.** It learns how far the mount's coordinates sit from the true position and adds that to every Go to. [Aim](aim.md#the-mounts-pointing-offset)
- **Meridian flip** with a visible plan, a search for the target after the slew, and the guiding calibration carried over. [Aim](aim.md#meridian-flip)
- **Plate solving.** Take a picture of stars and SkyCtl says where the telescope really points and what the scale of your optics is. It is for the Moon, the planets and night-time checks (the button is hidden on the Sun profiles, which never have stars). [Plate solving](plate-solving.md)

## Keep the target in view

- **Tracking** follows the full disc, a partial disc, a surface feature such as a sunspot, the Moon or a planet. One model of where the target is serves the outline, the tracking circle and the guider, and one bad measurement never moves the mount. [Track](track.md)
- **Calibration and guiding.** Calibrate both axes once, then turn on a gentle guider that corrects slow drift only, with an error graph. The calibration is remembered per side of the pier. [Track](track.md)
- **Carries on when the target is hidden.** In cloud or shadow the guider keeps going on the drift it has learned, for up to 45 minutes, and picks the target up again by itself. [Track](track.md)
- **Eclipses.** The next eclipse at your site with its contact times, a checklist, a chip on the picture that says what the app believes, tracking through totality and annular rings, and a rehearsal on the simulated camera. [More](more.md#eclipse), [Eclipse accuracy](../reference/eclipse-accuracy.md)
- **Profiles.** Sun in H-alpha or white light, Moon, Planet or Other change the words, the target the tracker looks for and the defaults; what does not apply is greyed with its reason, never hidden (one exception: the **Solve** icon on the rail is absent on the Sun profiles, which never have stars). [Profiles](profiles.md)

## Set up the camera and focus

- **Exposure, gain, offset, bit depth, binning and frame size.** Choose a region for a much higher frame rate, with a histogram per colour and clipping warnings. [Camera](camera.md)
- **Video and Still modes.** Video for live work; Still for one long exposure when you press Expose, shown first and saved as FITS when you press Save (with the plate solution if it was solved). [Camera](camera.md#long-exposure)
- **Cooler, fan and anti-dew heater** on the cameras that have them. [Camera](camera.md#cooler-cooled-cameras)
- **Darks and flats.** A guided workflow for each; only the 32-bit master is kept, it remembers the settings it was taken with, and the app says what differs. Flats belong to a filter. [Camera](camera.md#flats)
- **Colour cameras.** A colour live view with white balance; recordings stay raw. [Camera](camera.md#colour-cameras)
- **Filter wheel, rotator and flat cover**, each with a floating card on the rail, and the filter written in the file name and the FITS header. [Camera](camera.md#filter-wheel-and-flat-cover)
- **Focus assist and electronic focusers.** A sharpness score and its history for the Sun and for planets, autofocus, and a saved in-focus position per optical setup. [Camera](camera.md#focus-assist)
- **Optical setups.** A telescope with its Barlow or reducer, pixel size, profile, flat and dark, chosen from one list. [More](more.md#optical-setup-your-telescopes)

## Record

- **Single frames, sequences and scheduled bursts** ("100 frames every 30 s") as SER, PNG or FITS, through a RAM buffer so a slow drive never limits a fast camera. Pause, resume, and send the mount home or power off when it ends. [Record](record.md), [Recording modes](recording-modes.md)
- **HDR and prominence lanes.** A disc lane and a long-exposure lane in one cycle; the prominence view is a software coronagraph that blacks out the disc so you can set the exposure for the limb. [Recording modes](recording-modes.md)
- **Raw data is the product.** Recordings are raw; debayer, stretch and masks are for display only and say so. A sequence carries on by itself after a camera drop or a restart. [Record](record.md#a-sequence-that-carries-on-by-itself), [Capture formats](../reference/capture-formats.md)
- **Folders that explain themselves.** Day folders named in local time, and a `catalog.json` that names the dark and flat for each recording. [Record](record.md#files-file-manager)
- **Drive safety.** FAT32-safe file splitting, free-space checks, a safe-eject button, and recording to the SD card with a reserve kept free. [Record](record.md#safe-eject), [Settings](settings.md#storage)

## Stack and look

- **A separate, low-priority stacker.** It ranks frames, aligns many small patches (multi-point) so seeing does not blur the stack, keeps the best frames, applies your dark and flat, and stacks a colour recording as three planes, while you keep recording. [Stacking](stacking.md)
- **After each burst** choose to keep the video, stack it, or both. [Recording modes](recording-modes.md)
- **Seeing per burst.** Each burst gets a seeing score and a wobble, the **Best bursts** button ranks them, and **Stack the best N** combines the best frames of the day. [Stacking](stacking.md#seeing-which-bursts-were-the-best-and-stacking-the-best-ones-together)
- **The Files room.** A folder tree, stacks as thumbnails sorted by quality, checks on recordings (frame count, measured frame rate, *mostly dark*, *incomplete*), download of a file or a whole folder, bulk delete and re-stack. [Record](record.md#files-file-manager)

## Look after the computer

- **Settings** (the gear in the header): site and clock, storage, power, language, advanced and help. It always opens, also during a recording. [Settings](settings.md)
- **Languages.** The interface is offered in English, Spanish and French (the translations are by machine and not yet reviewed). [Settings](settings.md#language), [Translating the interface](../project/translating.md)
- **Power and computer.** A Pi's supply is watched, a laptop's battery is watched and a recording is stopped and saved before it runs flat, and the computer is kept awake while recording. [Settings](settings.md#power)
- **Updates and network.** Signed apt updates, a field Wi-Fi hotspot with a way back to the previous network, an optional password, and a Home Screen app on a phone. [Updating](updating.md), [Hotspot](hotspot.md), [Phone setup](phone-setup.md)
- **When something goes wrong.** Plain-language messages in a status bar you can open, recovery after a camera, mount or USB drop, a session log, and one diagnostics file to send us. [Troubleshooting](troubleshooting.md), [Sending diagnostics](sending-diagnostics.md)

## Work with other tools

- **A documented HTTP API** with an OpenAPI description served by the computer and a safety tag on every operation. [API](../reference/api.md)
- **An event journal.** Every event has a position, so a page or script that was away asks for what it missed and knows whether anything was lost. [API](../reference/api.md)
- **An MCP server** so assistants and scripts can read state and, with permission, act. [Agents](../reference/agents.md)
- **Built-in simulators** for the camera and the mount (including a Moon, a planet and a cooled colour camera), so you can try everything with nothing connected (they are hidden in the device lists until you tick **Show simulators**).
- **Guided tours and a glossary.** The first run asks what you want to do and lights up the controls that matter; a small **i** after a word opens its meaning. [Walkthrough](walkthrough.md), [Glossary](glossary.md)

Based on ideas and code from [Vidoxide](https://github.com/GreatAttractor/vidoxide) (MIT), see [NOTICE.md](https://github.com/skyctl-space/skyctl/blob/main/NOTICE.md).
