celestron-probe: a test tool for a Celestron mount (NexStar 6SE and others) on Windows
=====================================================================================

What it does: talks to the mount through the HAND CONTROL over a serial or USB cable and writes down what the mount
answers, in a file called celestron-report.txt. That file tells the SkyCtl developers what this mount can do.
It is a diagnostic test tool. It has not been run on a real Celestron mount yet.

First it only reads. Then, and only if you type MOVE (and later NUDGE), it moves the telescope a very small amount.
It never does a Go to or a sync, and never changes the tracking mode, place or time. It does not use the network.


SAFETY, read this
-----------------
* SUN: never let the telescope point at or near the Sun without a proper full-aperture solar filter on the front
  (cover or remove the finder too). The easiest way to be safe: run the test INDOORS or at NIGHT.
* Keep a hand near the mount's power switch during the movement tests. If the mount keeps moving, or does something
  you did not expect, SWITCH IT OFF.
* After the movement tests the mount may no longer be tracking. Switch it off and on (or align again) before using it.


What you need
-------------
* A Windows PC (64-bit, Windows 10 or 11).
* The cable to the hand control. Look at the bottom of the hand control:
  - a small USB socket: a mini-USB to USB cable is all you need;
  - no USB socket: Celestron's serial (RS-232) PC cable plus a USB-to-serial adapter.
  Do NOT plug anything into the mount's AUX port for this test.


Steps
-----
1. Download celestron-probe.exe into a normal folder, for example a new folder on the Desktop.
2. Set the telescope up indoors or under the night sky. Switch the mount on. If you can, align it on the hand control
   first (the report is more useful); if you cannot, run the test anyway.
3. Plug the cable into the hand control and the PC.
4. Close other telescope programs (CPWI, Stellarium, SkyPortal, ASCOM tools). Only one program can use the port.
5. Double-click celestron-probe.exe.
   Windows will warn that the publisher is unknown ("Windows protected your PC"), because the program is not signed.
   Click "More info" and then "Run anyway". Only do this for the file from the SkyCtl release page.
6. Follow the text in the black window. Press Enter to start. Reading takes about a minute.
7. When it asks, type MOVE and press Enter to allow the small movements (or just press Enter to skip them).
   Later it asks for NUDGE in the same way. Do not touch the hand control while it runs. Ctrl+C stops it.
   The movements are tiny: you will probably hear the motors more than see anything. The whole run takes a few minutes.
8. When it says Done, send back the file celestron-report.txt (it is next to the program; the window shows where).
   Running it again replaces the file, so copy it first if you want to keep it.
9. If you can, also tell us: does the cable have the small USB socket or not, was the mount aligned, and did you see
   or hear anything odd.


The Prolific driver problem
---------------------------
The USB hand control contains a "Prolific PL2303" chip. Windows' newest Prolific driver refuses some older chips.
How to check: right-click the Start button > Device Manager > "Ports (COM & LPT)".
* Good: a line such as "Prolific USB-to-Serial Comm Port (COM3)".
* Problem: a yellow warning sign, or a name like "... DOES NOT SUPPORT WINDOWS 11 ..." or
  "THIS IS NOT PROLIFIC PL2303. PLEASE CONTACT YOUR SUPPLIER".
What usually helps (we have not tried it with this mount):
  a. Install an older Prolific PL2303 driver (version 3.x), from Celestron's or Prolific's support pages only.
  b. In Device Manager right-click the port > Update driver > Browse my computer for drivers >
     "Let me pick from a list of available drivers on my computer" > choose the older version > Next.
  c. Unplug the cable and plug it in again, then run the program again.
If the port does not show at all, try another USB socket and another cable (some cables only charge).


What is in the report
---------------------
The serial ports found (name and USB maker and product codes), every command sent and every answer in hexadecimal
with its timing, and a short summary. It contains no place, time zone, date, serial number, or user or computer name.
Azimuth/altitude and motor position answers are left out on purpose (only how much they CHANGED is written), because
together with the sky coordinates and the time of the file they would show roughly where you are.
Open it in Notepad and read it before sending, if you like.


Source and licence
------------------
https://github.com/skyctl-space/skyctl/tree/main/tools/celestron-probe  (MIT licence)
The program includes the "serialport" library (MPL-2.0, https://github.com/serialport/serialport-rs).
