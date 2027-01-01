# The sky: the map, search and the object card

**What it does in this version.** You look an object up by name or number and the card tells you what it is and when it is up. **Go to…** on the card sends the mount there, after a question that moves nothing and a confirmation you read first. The sky is also drawn as a **map** under the search, and the same map is used on the deep-sky screen (see [Where the map is](#where-the-map-is)). Your lists and your own objects are in the sheet (below).

## Opening it and leaving it

On the **Aim** tab, under the Go to button, tap **Search the sky**. The same row is at the foot of the Go to card on the picture. The sky opens as a full-screen sheet; **Camera** at the top left (or Escape, or your phone's Back) takes you back to the picture, and the row you came from is selected again. The app's status bar stays visible under the sheet.

## Finding an object

Type in the search box: a catalogue number (**M 31**, **NGC 224**, **Caldwell 14** or **C 14**, **LDN 1622** for Lynds' dark nebulae, **RCW 38** for the southern emission regions), a name (**Andromeda**, **Vega**) or a body (**Jupiter**, **Moon**). The computer waits for a pause in your typing, then asks. Tap a result to open its card. The last eight objects you opened are listed when the box is empty.

Nothing found says so and what to try. When the computer is working on other questions it says **The sky is busy** and asks again by itself. While a **high-rate video recording** runs, new searches wait so no frames are lost (objects you looked at before still open). Long exposures never make them wait: a plan run, darks, flats, a recording in Still mode, or exposures of a second or more. A computer without the sky data says **No sky data yet** and what to install.

## The object card

The card shows the name, what it is, its size and magnitude, and one line that says whether it is up now, how high and in which direction. Under it: when it is highest, when it sets (or rises) and how far the Moon is. Altitudes are **geometric**: the air bends light a little, so a real object looks slightly higher. For the Sun, the Moon and the planets the size is that of the disc today, worked out from the distance (Saturn without its rings). Without a site set the card says so and offers **Open Site and clock**; Settings returns to the sheet with your object kept.

**Dark nebulae and emission regions** (the LDN and RCW lists) have a size and no magnitude, so the card shows the size instead; a Lynds dark nebula also shows its **opacity**, from 1 (the lightest) to 6 (the darkest). Their size is the catalogue's, which is rough: an LDN is drawn as a circle, since the catalogue gives an area and no shape. The Double Cluster is Caldwell 14: a search for **C 14** finds it first and then NGC 869 and NGC 884, which carry that number as a cross-reference. **Tonight** lists it once, as C 14. Objects with no magnitude come after those that have one in their block of dark hours and are ranked by how high they get, then by their size, never by brightness; a magnitude limit on the Tonight list leaves them out, since they have none to compare.

**Where to look.** Under the name the card says in words where the object is, with a small dial (north up, an arrow for the direction) and the degrees under the sentence: "East-south-east, about three fists up" (one fist held at arm's length is about 10 degrees). Low objects say "low: under one fist" and that trees and roofs may hide them, an object almost straight up says "Nearly overhead", and one that is down says when and where it rises. It follows the map's time: move the time strip and the sentence says "At 23:40 on the map's time" for that moment; otherwise it is now. The compass word is one of 16 points.

## Framing

Under the object's facts the card has a **Framing** block: the field of view your optics give (in degrees), the sampling in arcseconds per pixel, how long the object is as a percentage of the frame's short side, and a small drawing of the frame with the object inside it at its size and angle, with arrows for north (N) and east (E). The verdict is one of: fits, too big for this frame, or small in this frame (under a tenth of the short side). The frame is drawn at the rotator's sky angle if you have a rotator, else at the angle of the last plate solve, else with north up; the angle is counted from north towards east, the same number the rotator and the plate solve use. Without a connected camera, a focal length or a pixel size the block stays and says which one is missing. It moves nothing.

## Go to…

**Go to…** first asks the computer what it would do (nothing is sent to the mount yet) and shows the answer in the sheet: where the telescope will turn to (name, right ascension and declination of today) and by how many degrees (the distance on the sky; with a Sky-Watcher mount, if the Go to flips over the meridian, it says so and gives how far the right ascension axis turns instead, which can be half a circle for a target a few degrees away), how high the object is, how far the Sun is, and whether following the Sun, the Moon or a planet stops, or tracking is switched on. **Cancel** lies exactly where Go to… was, and the button that moves the mount is the row below it (orange; red only where the move is dangerous, near the Sun or below your limit), so a second tap in the same place can only cancel. The button says what will happen ("Go to M 33", "Go to my coordinates", "Go to the Moon", with "Tracking stops." in the heading), and an unusual move arms for 1.5 seconds first: the button is dashed and says "Ready in a moment." until it is live. The line "Nothing is sent to the mount until you press the button below." says it first. The question closes by itself after 30 seconds without a touch (time with the page hidden does not count, and a line counts the last 10 seconds); the sheet then says that nothing was sent and offers **Ask again**.

If the computer would refuse (no mount, the mount is parked, the clock is not set, the object is below the horizon, a recording is running), the confirmation shows the computer's own reason and what to do, with **Close**, and nothing is sent.

**Within 15 degrees of the Sun while it is up** the head says so ("M 33 is 11° from the Sun") and the red button stays asleep until you tick **A solar filter covers the telescope and the finder. Allow this one move.** The tick asks the computer for a permission that is good for 60 seconds, counted down on the screen, for this one move, and never saved. When it ends the tick clears and the button greys; tick again to ask again.

The button on the card is greyed, with its reason under it, when no mount is connected, the mount is parked, a recording is running, a Go to is already moving, no site is set, or the object is below the horizon (and when it rises). An object the computer does not know (for example one of your own that does not exist yet) says so in words.

## Where the map is

It is one map with the same drawing everywhere; only the surroundings differ.

* **The Sky sheet** (this page): opened from **Search the sky** on the Aim tab, on a phone as well as a tablet or laptop. It is what the solar screens use.
* **Deep-sky screen, tablet and laptop:** **Plan**, **Frame** and **Sequence** each have the map in their main area, with the object's card or the plan beside it. A tap selects, in that workspace's own selection, and moves nothing; moving the mount is always the card's **Go there now**, after its question. **Layers** are kept for each view, so a change in Plan does not change Frame or the Sky sheet. See [Deep sky](deep-sky.md).
* **Deep-sky screen, phone:** the map is shown read only under **More** (Plan and Frame): you can select, zoom and use Layers, and nothing else. The Sequence workspace with its map is not shown on a phone.
* While the Sky sheet is open it takes the one map; the workspace's own map gives it up until you close the sheet.
* While a recording runs, the map does not change size or move by itself. During a high-rate video recording a chip also says new searches wait.

## The map

Under the search box the sky is drawn as a map, from the place and the clock the computer has (Settings, Site and clock): what is above you now, with the Sun, Moon and planets the computer computed, and a cross where the mount points. Drag to move the view, pinch or use **+** and **-** to zoom, and **Centre the view** to come back. The map never changes size: the panel with the lists and the object card lies over its lower part (or beside it on a phone held sideways), and when you pick an object the map puts it in the part that shows. The handle at the top of the panel makes it taller or shorter. At its tallest the panel covers the whole map: **Show map** brings the map back, and the sheet never reopens at that height.

Deep-sky objects are drawn as outlines at their size: a **dark nebula** (Lynds' LDN list) with a dashed line, an emission region (RCW) and the other objects with a solid one, in the colour of the theme (strict red in the red theme). A name is written beside an outline only when it is large on the screen, so zoom in to read the dark nebulae.

**Tapping an object on the map only selects it**: it opens the same card as picking it in the search, and nothing moves. Moving the mount is always the card's **Go to…** and its question. The red **Stop** strip that shows while the mount moves lies over everything, the map and the panel included.

**Layers** (top left of the map) switches what is drawn: stars and their names, galaxies, clusters and nebulae, the Sun, Moon and planets, the constellation lines, the meridian, the equator, the grids, the horizon, where the mount points, the camera's field, your list and your own objects. A layer that draws nothing in this version is greyed and says so. The moons of the planets are a layer too. The choice is kept on this phone, for each profile.

**Time on the map** (the sky strip at the bottom left) shows the sky, with the Sun, Moon and planets, at another time. The strip is coloured by the Sun's light through the night (day, civil, nautical and astronomical twilight, dark), a line is the Moon's height (the Sun's height on a Sun profile), dots mark sunset, the start of the dark, Moonrise, Moonset and the highest point of the object you picked, and a white line is now. Drag the orange handle, or press the arrow keys (10 minutes; with Shift an hour), Home and End (dusk and dawn), Page Up and Page Down (a night later or earlier). On the Moon, planet and Other profiles it runs from noon to noon, on a Sun profile from midnight to midnight, and the arrows at its ends step a day; on deep sky it has the night's axis, the night picker sets the date, and the night's targets are thin bars along its foot. It changes the map only, never the mount or the computer's clock; **Now** brings the map back to the present. **Frame** (next to the zoom) puts the camera's field on the object you picked and centres the map on it; press it again to put the field back on the mount. It is greyed until the computer knows the camera and the optics.

The map follows the app's theme; in the **red** theme it is the map's own strict red. If the map cannot start (no WebGL on the phone, or the sky data is not installed on the computer) the sheet says so and the search, the card and Go to keep working; **Try again** asks again.

The colour pictures that the map shows when you zoom in come in their own package, `skyctl-sky-colour`, which `sudo apt install skyctl` installs by default. Without it the map is the same, drawn from the data pack's own all-sky picture, and **Settings, Sky** says in one line how to add them (`sudo apt install skyctl-sky-colour`); once they are installed it names their version ([Updating](updating.md#the-colour-sky-picture-is-a-package-of-its-own)).

**Settings, Sky** has a row that opens Site and clock, and the credits of the sky data (the stars from ESA's Hipparcos and Tycho-2 catalogues, the objects from OpenNGC, the dark nebulae and emission regions from Lynds (1962) and Rodgers, Campbell and Whiteoak (1960) (their terms are not confirmed, see NOTICE.md), the pictures from the Digitized Sky Survey and ESA's Gaia) with their licences, as the data pack lists them. The code of the map is MIT; the star and picture files are for non-commercial use.

*Tried on the simulators only; not on a phone or tablet in the field.*

## Star density

The map shows only the bright stars when the view is wide (the whole Milky Way) and adds fainter ones as you zoom in, so a wide view stays calm and the constellations stand out. The faintest star drawn follows the width of the view: about magnitude 4.3 at the widest, 4.9 at 90 degrees, 6.6 at 20 degrees and the faintest the data has from about 1 degree. Below a field of about 3 degrees the map also reads the **deep star pack** the computer carries (stars down to magnitude 12 within 5 degrees of the ecliptic and 2 degrees of the Messier, Caldwell and planetary-nebula framing targets, 4.7 MB, ESA's Hipparcos and Tycho-2 catalogues, non-commercial use), so a narrow field in the Frame view shows tens more stars; elsewhere the data stops at magnitude 9 and the field stays as sparse as before. A computer without the pack draws the base stars. Names of stars follow the same rule, so a wide view carries only the names of the brightest ones. **Settings, Sky, Star density** has **Fewer**, **Standard** (the default) and **More**, which move the limit one magnitude down or up at every zoom. It is a setting of this phone or computer, not of the computer that runs SkyCtl; slow mode (below) sets its own limit while it is on.

## Slow mode

On a page whose address starts with `http://` (not `https://`) and is not the computer's own, **Safari** runs the map's engine without its fast mode (Apple says this is intended), and the map can be about twenty times slower to draw. The map then notices it by itself: when it starts it times a short loop (it never looks at which browser you use), and when the loop is that slow a small note appears on the map, **Slow mode: this page is not secure, so Safari runs the map without its fast engine**, with **How to speed it up** and a close button (the mode stays on for the visit). In slow mode the map draws fewer things: the names of stars, objects, constellations and the moons of planets are off and only stars down to magnitude 6.5 are drawn, and the map is redrawn at most 15 times a second (10 while you drag or pinch) at the screen's plain resolution, so it answers instead of queueing frames. A layer you switch on yourself in **Layers** stays on.

**How to speed it up:**

* Turn on the **Secure address** (Settings, Secure address) and open the computer from it, or use the Tailscale HTTPS address (Settings, Remote access). A Home Screen icon made from either is fast too. See [The Secure address](secure-address.md).
* On an iPhone or iPad every browser uses Apple's engine, so Chrome there is slow in the same way. Chrome on a computer or an Android phone is not affected.
* Until then, slow mode is the way the map stays usable on a plain address.

**Settings, Sky, Slow mode** has **Automatic** (the default: follow the timing), **Always** (slow mode on, with the note) and **Never** (the map draws everything, slow or not). It is a setting of this phone or computer, not of the computer that runs SkyCtl.

On any device the map also watches its own frames. When many in a row take too long it draws less finely (a lower resolution, and the finest sky pictures wait) and, once, a small note at the top of the map says **Drawn less finely to keep up on this device**, with **Why** and a close button. It never changes what is drawn (objects, labels, layers) and it steps back up by itself after a few quiet seconds. The same three choices cover it: Automatic lets it happen, Always starts at the lower detail, Never turns it off. The note does not appear together with slow mode's own note.

## My lists and my own objects

The sheet opens on tabs: **Solar system**, **Searched before** and **My lists**, and on the **Other** profile a first one, **Tonight**: the objects that stay high enough for long enough in the dark, with the best time, the greatest height, the hours in the dark and a line when the Moon is near (without a site it says so and opens Settings). Your profile chooses the one it opens on and nothing is locked by it: on the Sun, Moon and planet profiles the sheet opens on **Solar system** (on the Other profile it opens on Tonight and Solar system is the last tab). On a Sun profile the first row is the Sun, with the reminder that a solar filter comes first; on the Moon profile the Moon is first and says how much of it is lit, and when it rises or sets; on the planet profile the planets that are up now come first, the highest first. A body that is down is quieter and says "Below the horizon now" but still opens, and a body within 15 degrees of the Sun says that a Go to will ask for the solar filter. By day the other profiles say that stars and deep-sky objects are not visible now. Search is always there, on every profile. Once you pick a tab yourself, the sheet remembers it. A list is yours, ordered, and kept on the computer (not on the capture drive), so every phone and computer that opens SkyCtl sees the same lists.

- **Make a list:** **My lists**, **New list**, a name, **Create**. Rename or delete it with the pencil and the cross at the top of the list. Delete asks first, and then offers **Undo** for ten seconds that brings the same list back.
- **Add an object:** open its card and tap **Add to list**, then choose a list or **New list**. The answer names the list (**M 33 added to Autumn galaxies**) and has **Undo**. An object is in a list once.
- **Order and notes:** every row has **up** and **down** buttons (there is no dragging), a pencil for a short note, and a cross that takes it out of the list. The row itself opens the object's card.
- **Your own objects:** **Add an object by coordinates** takes a name and a J2000 position. The right ascension is hours, minutes and seconds, or degrees if you switch (each computer says its unit); the declination has a sign, degrees, arcminutes and arcseconds. The computer reads the position back under the fields so you can check it, and it says in words what is out of range. An object of your own is marked **Your own object** on its card; when its name is the same as a catalogue object it says so, and a search lists the catalogue's first.
- **Go to from a list:** a row only opens the object's card. Moving the mount is always the card's **Go to…**, with the same question and the same confirmation as anywhere else (the same component); nothing in a list moves the mount by itself.
- **Changed elsewhere:** if another phone or computer saved the same list after you opened it, the sheet says **This list was changed elsewhere** and does not overwrite anything. **Load their version** drops your last change; **Keep mine** saves yours over theirs. Too many changes in a second say so and try again; a list that cannot be read is a quiet line, and the lists that can be read are shown.

*Tried on the simulators only; not on a phone in the dark or with gloves.*

## While the mount moves

After a Go to starts, the sheet stays open. While the mount moves (for a Go to started here or on the Aim tab), a strip at the foot of the sheet shows **Going to M 33**, how far is left (and "second step" when the computer corrects the aim) and **STOP**, which stops the mount the same way as the red Stop on the Aim tab (64 px high, nothing tappable within 12 px). When the connection to the computer is lost, STOP is greyed and says the mount finishes by itself and must be stopped at the mount or its hand controller. When the move ends the strip says **At ...** (a mount always says it arrived: a plate solve shows where it really points) or **Stopped before ...**, with **Show the camera**.

*Tried on the simulators only; not on a phone in the dark or with gloves.*
