# Windows app: first trial with real hardware (2026-12-25)

The first time the experimental Windows app ([ADR 0094](../adr/0094-windows-is-experimental-and-never-costs-linux.md)) met real hardware: **one PC, two cameras and one mount**. It does not say that Windows is tested.

## The setup

- A Microsoft Surface, Windows 10 build 19045, x64, with little free memory. Tested by the owner at the PC and over the network from another computer.
- Two cameras: a Player One Apollo-M MINI (mono) and a ZWO ASI462MM (mono, 1936 x 1096). ZWO's and Player One's Windows camera drivers had been installed beforehand, so **what happens without them was not tried**. The PC had no free USB port for a camera and the mount together.
- One mount, a ZWO AM3 over USB, in one session with the owner watching.
- SkyCtl 0.34.0 installed by the owner, updated in the app to 0.35.0.

## What worked

- **Installing:** the installer offered Microsoft's runtime download, and it worked.
- **Updating:** *Check for updates* in the tray menu took 0.34.0 to 0.35.0 the first time.
- **First-run setup:** the phone's location.
- **Player One camera:** detected; live 1944 x 1472 16-bit at about 67 fps; live view and the MJPEG stream; binning 2 and back; a 2 s still saved as FITS.
- **Recording:** SER bursts, 2 x 200 and 2 x 60 frames, no dropped frames, about 82 to 92 MB/s to the internal drive.
- **Stacking:** with *video + stack* the bursts were stacked from disk after recording (4 stacks, 25 percent of the frames kept).
- **Files:** the file list, the archive download (tar), deleting.
- **Diagnostics from the web page:** the zip was made. It was checked: no user name, computer name, addresses or coordinates.
- **Diagnostics from the tray:** *Save diagnostics...* worked on the PC (the content of that zip was not checked by us).
- **ZWO camera (ASI462MM):** detected and opened; two SER bursts of 250 frames with no dropped frames, stacked from disk afterwards; binning 2 and back; a half-size region and back; a 2 s still saved as FITS; a snapshot; deleting. It ran at about 10 fps at full frame 16-bit and 40 fps at the half-size region, about 43 MB/s: apparently a **USB 2 link**. A USB 2 cable was used first and it was reconnected; which cable and port were in use for these figures is not confirmed, so this says nothing about USB 3 speed.
- **Libraries:** all nine makers' libraries load (loading only; cameras of two makers were tried).

## The mount (ZWO AM3 over USB)

- **Connecting:** found by detect on `COM3` (Windows names it *USB Serial Device*; no extra driver was mentioned). Connected, read at home.
- **Slew pad:** 60x on both axes, and 8x with the dead-man lease: it moved and stopped, and the lease stopped a move by itself. 16x and 32x were refused as unsupported, as expected from the mount's speed list.
- **Go to Sun:** a turn of about 113 degrees finished with tracking on; the mount's own reading was 0.1 arcmin from the computed Sun. There was no camera on it, so **the optical pointing was not checked**.
- **Stop:** *Send home*, then *Stop* partway: accepted in 0.4 s, and the owner watched it halt. *Send home* again reached home (the owner confirmed).

## The capture drive and ejecting it

A removable exFAT drive (`D:`). The capture folder an older version had made on it was picked up and used, as designed. Ejected through the web API: *Safe to remove the drive* came back in 1.3 s, SkyCtl reported the drive as not mounted, and the owner saw `D:` disappear from Windows. **The refusals were not tried** (while recording, or while another program holds a file open), nor was plugging the drive back in.

## What did not work, or needs a note

- **Windows Firewall and a *Public* network.** The firewall question was answered with private networks only. The Wi-Fi was marked *Public*, so phones and other computers could not connect (timeouts on ports 80 and 8080) until it was set to *Private*. Detecting this and warning about it is being worked on.
- **The computer name step of the first-run setup failed** with a D-Bus error. Windows does not let SkyCtl change the name; a fix is being worked on.
- **Low memory.** The RAM buffer held about 87 frames here, so a 200-frame burst did not fit: once it was full the frame rate fell to about 24 to 40 fps (no frame was dropped). Stacking from memory was refused with a clear notice for lack of RAM, and the *memory is running low* warning appeared (297 MB free).
- **Two *camera stopped answering* events**, one with each camera, came from the computer being moved and cables being unplugged or swapped (the owner's account). The one with the Apollo-M MINI (*timeout waiting for frame*) reconnected by itself.

## Not tried

With the mount: guiding, tracking with a camera, the meridian flip, park and sync. Bluetooth is not supported on Windows. Any other mount; any filter wheel, focuser, rotator or flat panel; a refused eject or re-plugging the drive after one; a camera of any other maker, or another model; a camera on a PC without its maker's driver. Also: how fast a recording to a USB drive goes.
