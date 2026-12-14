#!/usr/bin/env python3
"""Read-only probe of an OnStep / OnStepX mount's USB serial port: what it calls itself, so SkyCtl can tell mounts that run the same firmware apart.

    python3 scripts/probe-onstep.py /dev/ttyUSB0            (Linux; a Pi: /dev/serial/by-id/usb-... also works)
    python3 scripts/probe-onstep.py /dev/cu.usbserial-XXXX  (macOS)
    python3 scripts/probe-onstep.py COM3                    (Windows, with pyserial installed: pip install pyserial)

It sends only questions (:GVP# :GVN# :GVM# :GVC# :GVH# :GVD# :GVT# :GU# :GR# :GD#): product, version, build date, the product description the maker set,
the board design (the pinmap) and the mount's status and position. It never sends a start, goto, sync or setting command, so it cannot move the mount or
change anything. It tries 9600 and then 115200 baud. Needs Python 3 and, off Linux and macOS, pyserial. Send the whole output to whoever is writing the
driver: the two lines that matter are `:GVC#` (description) and `:GVH#` (the board).
"""
import os, select, sys, time

QUESTIONS = [(":GVP#", "product name"), (":GVN#", "firmware version"), (":GVM#", "name and version"), (":GVC#", "product description set by the maker"),
             (":GVH#", "hardware: the board design (pinmap)"), (":GVD#", "firmware build date"), (":GVT#", "firmware build time"),
             (":GU#", "status"), (":GR#", "right ascension"), (":GD#", "declination")]
BAUDS = [9600, 115200]


def open_posix(path, baud):
    import termios
    rates = {9600: termios.B9600, 115200: termios.B115200}
    fd = os.open(path, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    a = termios.tcgetattr(fd)
    a[0] = 0; a[1] = 0; a[3] = 0
    a[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
    a[4] = a[5] = rates[baud]
    a[6][termios.VMIN] = 0; a[6][termios.VTIME] = 0
    termios.tcsetattr(fd, termios.TCSANOW, a)
    termios.tcflush(fd, termios.TCIOFLUSH)
    return fd


def ask_posix(fd, cmd, wait=1.0):
    os.write(fd, cmd.encode())
    out, end = b"", time.time() + wait
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.1)
        if r:
            chunk = os.read(fd, 256)
            out += chunk
            if out.endswith(b"#"):
                break
    return out.decode("latin-1")


def probe(path):
    try:
        import serial  # pyserial: Windows, and anywhere it is installed
    except ImportError:
        serial = None
    for baud in BAUDS:
        print(f"--- {path} at {baud} baud")
        if serial is not None:
            port = serial.Serial(path, baud, timeout=1.0)
            time.sleep(1.5)
            ask = lambda c: (port.write(c.encode()), port.read_until(b"#").decode("latin-1"))[1]
        else:
            fd = open_posix(path, baud)
            time.sleep(1.5)
            ask = lambda c: ask_posix(fd, c)
        first = ask(":GVP#")
        print(f"{':GVP#':7} {'product name':42} -> {first!r}")
        if "step" not in first.lower():
            print("  (no OnStep answer at this speed)")
            continue
        for cmd, what in QUESTIONS[1:]:
            print(f"{cmd:7} {what:42} -> {ask(cmd)!r}")
        return True
    print("\nNothing answered like an OnStep controller. Is the mount switched on, and is this its USB port (a CH340 or CP210x serial adapter)?")
    return False


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    sys.exit(0 if probe(sys.argv[1]) else 1)
