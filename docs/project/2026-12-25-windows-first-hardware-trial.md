# Windows app: first trial with real hardware (2026-12-25)

The first time the experimental Windows app ([ADR 0094](../adr/0094-windows-is-experimental-and-never-costs-linux.md)) met real hardware: **one PC, one camera and one mount**. It does not say that Windows is tested.

## The setup

- A Microsoft Surface, Windows 10 build 19045, x64, with little free memory. Tested by the owner at the PC and over the network from another computer.
- One camera, a Player One Apollo-M MINI (mono). The camera and the mount were tried one at a time: the PC had no free USB port for both.
- One mount, a ZWO AM3 over USB, in one session with the owner watching.
- SkyCtl 0.34.0 installed by the owner, updated in the app to 0.35.0.

## What worked

- **Installing:** the installer offered Microsoft's runtime download, and it worked.
- **Updating:** *Check for updates* in the tray menu took 0.34.0 to 0.35.0 the first time.
- **First-run setup:** the phone's location.
- **Camera:** detected; live 1944 x 1472 16-bit at about 67 fps; live view and the MJPEG stream; binning 2 and back; a 2 s still saved as FITS.
- **Recording:** SER bursts, 2 x 200 and 2 x 60 frames, no dropped frames, about 82 to 92 MB/s to the internal drive.
- **Stacking:** with *video + stack* the bursts were stacked from disk after recording (4 stacks, 25 percent of the frames kept).
- **Files:** the file list, the archive download (tar), deleting.
- **Diagnostics from the web page:** the zip was made. It was checked: no user name, computer name, addresses or coordinates.
- **Libraries:** all nine makers' libraries load (loading only; one camera was tried).

## The mount (ZWO AM3 over USB)

- **Connecting:** found by detect on `COM3` (Windows names it *USB Serial Device*; no extra driver was mentioned). Connected, read at home.
- **Slew pad:** 60x on both axes, and 8x with the dead-man lease: it moved and stopped, and the lease stopped a move by itself. 16x and 32x were refused as unsupported, as expected from the mount's speed list.
- **Go to Sun:** a turn of about 113 degrees finished with tracking on; the mount's own reading was 0.1 arcmin from the computed Sun. There was no camera on it, so **the optical pointing was not checked**.
- **Stop:** *Send home*, then *Stop* partway: accepted in 0.4 s, and the owner watched it halt. *Send home* again reached home (the owner confirmed).

## What did not work, or needs a note

- **Windows Firewall and a *Public* network.** The firewall question was answered with private networks only. The Wi-Fi was marked *Public*, so phones and other computers could not connect (timeouts on ports 80 and 8080) until it was set to *Private*. Detecting this and warning about it is being worked on.
- **The computer name step of the first-run setup failed** with a D-Bus error. Windows does not let SkyCtl change the name; a fix is being worked on.
- **Low memory.** The RAM buffer held about 87 frames here, so a 200-frame burst did not fit: once it was full the frame rate fell to about 24 to 40 fps (no frame was dropped). Stacking from memory was refused with a clear notice for lack of RAM, and the *memory is running low* warning appeared (297 MB free).
- **One camera timeout.** About 4 minutes after opening the camera: *camera failed: timeout waiting for frame*. It reconnected by itself. Cause unknown; seen once.

## Not tried

With the mount: guiding, tracking with a camera, the meridian flip, park and sync. Bluetooth is not supported on Windows. Any other mount; any filter wheel, focuser, rotator or flat panel; ejecting a drive; *Save diagnostics* from the tray; any other maker's camera. Also: a USB drive for the recordings.
