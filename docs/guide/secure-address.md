# The Secure address

*Linux only: the Secure address is not in the [Windows](windows.md#features) and [macOS](macos.md#features) apps.*

!!! note "Tested on simulators only"
    The Secure address was built and tested against stand-ins for the project's name service and for the certificate authority. It has not yet been run on a real computer with a real phone. The places where this page says *not checked yet* are the ones to watch on the first real try.

## What it is for

The computer normally answers on a plain address such as `http://skyctl.local:8080`. It works, but two things are not good about it:

- **Safari on an iPhone or iPad runs the pages much slower** on a plain `http://` address (the sky map, for one). Apple turns the fast code path off for pages that are not secure. Other browsers on an iPhone or iPad use Apple's engine and are slow in the same way.
- **Your password travels without encryption** on your own Wi-Fi.

The Secure address gives the computer a real `https://` name that your phone trusts, with no certificate to install on the phone and no account to make. The name looks like `https://k3x9q2m7a1bd.skyctl.link` (a random name the computer is given). Your plain address keeps working all the time: the Secure address is added next to it, never in its place.

## How to turn it on

1. Open the computer on its plain address, as you do today.
2. Open **Settings** (the gear in the header), then **Secure address**.
3. Press **Turn on**. The computer needs the internet **once**, for a minute or two: it gets its name, then a certificate. The page shows how far it is. If the computer has no internet, or its clock is not yet set, the page says what it is waiting for and tries again by itself.
4. When the page says the address is ready, open it **yourself** on the phone: scan the QR code with the camera, press **Open the secure address**, or type it. Then add it to the Home Screen.

Only an Admin sees this section.

## On an iPhone or iPad

Safari stays slow if the page was only *sent* to the secure address from the plain one (a link, a redirect, a reload). The address has to be **opened** from outside: scanned from the QR code, typed, a bookmark, or a Home Screen icon. So:

1. Scan the QR code shown in Settings, Secure address, or type the address.
2. In Safari press Share, then **Add to Home Screen**. Open the computer from that icon from now on.
3. Sign in again. The secure address is a different address for the browser, so the sign-in you made on the plain one does not carry over, and neither do the settings kept in the page.

An old Home Screen icon of the plain address keeps working; remove it when you no longer need it.

## Ports

| Address | Port |
| --- | --- |
| Plain | 80 and 8080 |
| Secure | 443, or 8443 when 443 is not free on the computer |

You do not need to type a port for 80 or 443. The page shows the full address, with the port when it is needed. Nothing on the secure port is opened until the computer holds a valid certificate for its name.

## What the page says is wrong

The page checks whether **this device** can reach the secure address and says so.

- **"Reachable from this device."** Everything is fine. (**"You are on the secure address now."** when you opened the page from there.)
- **"Not reachable from this device yet."** Wait a minute (a new name needs a moment to spread) and press **Check again**. If it stays like that:
    - Some home routers refuse a public name that points to a private address. This is called *rebinding protection*. It is on by default in some routers (a Fritz!Box, for one). In the router, allow the name shown on the page (most routers have a list of allowed names), or turn that protection off for it. The router's own help says where.
    - A DNS filter on your network (Pi-hole, AdGuard, a "family" DNS) can do the same.
    - Away from home you can use [Tailscale](remote-access.md) instead; it gives a secure address of its own.
- **The computer has no internet.** Turning it on and renewing need the internet. Without it the page says so, and the plain address keeps working.
- **The clock.** The computer waits for a time server before it asks for a certificate. That also needs the internet once.
- **A warning about the certificate date.** The certificate lasts about three months (it will get shorter in the coming years) and the computer renews it by itself. It needs the internet about once a month for that. About three weeks before the end the page tells you. After the end the secure address stops opening; the plain address still works.

Press **Try again now** to make the computer try at once instead of waiting for its own timing (not more than once in ten minutes).

## If the weekly limit is reached

Let's Encrypt, the free service that issues the certificates, allows 50 new certificates a week for all SkyCtl computers together. When that limit is reached the page in Settings, Secure address, says **Our certificate limit for this week has been reached** and when the computer tries again by itself (the time Let's Encrypt gives, never more than a week away). Nothing is lost and nothing needs doing: your address is set up automatically when the limit resets. Meanwhile you can:

- keep using the computer at its normal address;
- use the Tailscale secure link if you have set it up (see [Remote access](remote-access.md));
- open it from another computer or an Android device, where the page runs fast without the secure address.

On an iPhone or iPad every browser, Chrome included, uses Safari's engine, so another browser does not help there: the choices are to wait, to use Tailscale, or to use another device.

**Try again now** is greyed, with the reason written under it, until the time the limit resets: asking earlier only counts against the limit again. The status bar does not offer the secure address on an iPhone or iPad meanwhile; it points to this page instead.

## On the computer's own Wi-Fi hotspot in the field

When the computer makes its own Wi-Fi network (see [Field networking](hotspot.md)), the phone has no router and probably no way to look the name up on the internet. While the Secure address is on, the computer answers the lookup for **its own name only**, with its hotspot address `10.42.0.1`, and nothing else: it does not pass other lookups on, and it does not give the phone a route to anything. The phone will still say *No Internet Connection* for that Wi-Fi: stay connected. With no internet and no home network the computer has nothing to tell anyone, so while its certificate is good and not yet due for renewal, Settings, Secure address still says the address is ready. *Not checked yet on a real computer and phone:* whether an iPhone uses the computer for that lookup on a Wi-Fi with no router.

## What is public

- The **name** (`<random>.skyctl.link`) and the **private address** it points to (an address like `192.168.1.20`, which only devices on your own network can reach). Anyone who looks the name up can see both. Certificate logs also show the random name, never your private address.
- The project's service learns the random name, the computer's public key and the public internet address the computer connects from, when it registers or renews.
- The project's service **never** receives pictures, your place, your password, your sign-ins, or the traffic between your phone and the computer. The certificate's private key is made on the computer and never leaves it.

## Turn it off or forget it

- **Turn off** stops using the address. The name and the certificate stay on the computer, so turning it on again is quick.
- **Forget this address** asks the project's service to remove the name, then deletes the computer's keys and certificate. Turning it on again makes a **new** name, and a bookmark or Home Screen icon of the old name stops working. Do this before you give the computer away or reset it.

The same steps by script are in the [API reference](../reference/api.md#the-secure-address-adr-0085-slices-h2-and-h3-the-boxs-side-and-its-tls-listener). Why it is built this way, and what was measured, is in the [design note](../project/secure-address.md).
