# Translating the interface

SkyCtl's page is translated into **Spanish** and **French** (epic #335). English is the source and the fallback. This page is for the person who adds a string, the person who translates, and the person who reads the translation before a release. The decisions behind it are in [ADR 0053](../adr/0053-translate-the-interface-by-key-and-let-the-server-send-keys.md).

**The rule of the owner (2026-12-11):** astronomical and imaging terms stay in English (in italics where the language has no word of its own); the tests stay in English. **Changed by the owner on 2026-12-14:** a machine translation is shipped without waiting for a native reader; contributors review it through an issue (Spanish: #452), and the page does not mark the language as unreviewed. The review log at the end of this page says what has been read and by whom.

## What is where

| What | Where |
|---|---|
| The page's English, one flat file of `key: text` | `web/src/i18n/en.json` |
| Spanish and French (only the keys that are translated; a missing or empty one shows the English) | `web/src/i18n/es.json`, `web/src/i18n/fr.json` |
| The guided tour and the glossary: their English stays in the JSON the manual's generator reads | `web/src/content/tour.json`, `glossary.json`; the keys of a translation are derived: `tour.level.<id>.title`, `tour.step.<level>.<step>.text`, `glossary.<id>.short` (`web/src/i18n/contentKeys.mjs` says exactly which) |
| The server's messages: the English catalog (the source) | `crates/server/data/messages.en.json`; the page's copy is `srv.<key>` in `en.json` (`node web/scripts/check-i18n.mjs --sync` copies it) and the translations are `srv.<key>` in `es.json` and `fr.json` |
| The lookup | `web/src/i18n/index.tsx` (`t`, `rich`, `T`, `En`, `tr`), `core.ts` (the pure part, unit-tested) |
| The check, run by CI | `web/scripts/check-i18n.mjs` |
| The extraction script (finds text that is not a key yet, and converts it) | `web/scripts/i18n-extract.mjs` |

## Adding a string to the page

1. Write the English text in the component through a key: `t('record.start_now')`, never a literal. The key is a stable dotted name (`area.what_it_says`): it is **never changed** when the wording is, so a translation is not lost; a new meaning gets a new key. Put it in `en.json` (sorted by key).
2. **Whole sentences, not pieces.** "Start · 100 frames" is `t('record.start_frames', { frames: 100 })` with the text `Start · {frames} frames`, because the word order differs between languages. Never add two keys to be glued next to each other, and never build a sentence from a state word and a template: one key per case, or a parameter for the state word.
3. **Parameters are named**: `{frames}`, `{name}`, `{minutes}`. A number passed as a number is written with the language's decimal separator (no thousands grouping); a text goes in as it is.
4. **Plurals**: pass `count` and write `key_one` and `key_other` (and `_zero`, `_two`, `_few`, `_many` only where English needs them; the translator adds the categories their language needs). English: `"cooler_frames_one": "{count} frame"`, `"..._other": "{count} frames"`. Spanish and French are `one` / `many` (millions) / `other`; French counts 0 as `one`.
5. **Markup** inside a sentence: `<b>..</b>`, `<code>..</code>`, `<em>`, `<i>`, `<kbd>`, `<br/>` and `*term*` are understood by `rich(key, params)` (it returns nodes) and by `<T k="key" p={{..}} />`. A sentence that holds a button or a link is split into the sentence parts and the control, each its own key.
6. Things that are not text stay out of the files: units (`MB`, `ms`, `px`) are part of the sentence, not translated separately; identifiers, class names, API values and settings keys are not keys.
7. A module-level label (outside a function) must be read when it is used, not when the page loads: use a getter (`get label() { return t('...') }`, see `PROFILES` and `TABS`).
8. Run `node web/scripts/check-i18n.mjs`. It fails when a key is used and missing, and tells you the keys of `en.json` nothing refers to (`--prune` removes them). It also fails when a catalog writes a key twice.
9. A new control that a first-time user needs gets a step in `tour.json` or a term in `glossary.json` (see AGENTS.md); their keys come from their ids.
10. User-facing text that the manual quotes (a button's name, a tab's name): when you rename it, update `docs/guide/`.

`node web/scripts/i18n-extract.mjs` lists what is still a literal in `web/src` (`--list`, `--audit`) and `--write --broad` converts what can be converted safely. It is how the page was converted; run it after a larger change to see what slipped through.

## Adding a message to the server

A notice (`self.notice_key("warning", "notice.what_happened", &[("name", name.to_string())])`) and an error (`Err(crate::msg::keyed("error.what", &[]))`) are made from the catalog: add the key and its English template to `crates/server/data/messages.en.json` (`{name}` parameters; `_one` / `_other` variants chosen by a `count` parameter), pass the parameters as strings, and the text is made from them. The unit test `msg::tests::every_key_in_the_code_is_in_the_catalog_with_its_parameters` fails if a key is missing or a template names a parameter the call does not give. Then `node web/scripts/check-i18n.mjs --sync` copies the catalog into `en.json` as `srv.*`. The text of an existing message must not change when it is converted: the API and the logs read it. Messages that carry no key still work: the page shows their English.

A parameter that is free text of someone else's (an operating-system error, a device's reply) is a parameter, and the translation puts it in as it is: keep it at the end of the sentence or between punctuation, so the grammar around it stays right.

### Terms: a word the server puts into a sentence

A parameter that is a **word** (the Sun, the Moon, a planet, `east` or `west` for the pier, the camera or the optical setup a tag belongs to) is not a free string: the server sends a term id (`"@sun"`) and the page writes the word in the language, with its article. To add one:

1. Add `term.<id>` (the bare word) and, where the sentence needs an article, `term.<id>.the` (`the Sun`) to `messages.en.json`. The ids are lower-case words (`sun`, `east`). Run `node web/scripts/check-i18n.mjs --sync` (it copies them into `en.json` under `term.*`).
2. At the call site pass `crate::msg::term("sun")` (it is `@sun`) as the parameter, instead of the English word. The text on the wire must not change: add the old and the new string to the table test `a_message_with_a_term_reads_exactly_as_before` in `msg.rs`. Where the English sentence used the word with its article ("the Sun"), the template says `{name_the}`; where it wrote "The {noun}" it keeps `{noun}`.
3. Add the language's forms to `es.json` and `fr.json`: `term.sun` = `Sol` and `term.sun.the` = `el Sol`. A language that has started on terms must have every `term.<id>` (the check fails otherwise); the `.the` form may be missing where there is no article (`Marte`).
4. In the sentence write the form it needs: `{noun}` the bare word, `{noun_the}` the word with its article (`el Sol`, `la Luna`), `{noun_The}` the same with a capital for the start of a sentence (`El Sol se perdió`). They are one parameter for the check.
5. **Contractions.** Spanish `de el` is `del`, `a el` is `al`; French has `du`, `au`, `de la`. A placeholder with its article after `de` or `a` would read wrong for the Sun, so write the sentence with another preposition ("la posición calculada para {name_the}", not "la posición de {name_the}") or with the bare form.
6. A gendered word that follows the term (an adjective, a pronoun: "la" or "lo") must not guess the gender: repeat the term or rephrase ("vuelve a centrar {noun_the}", not "céntrala").

The terms today: `sun`, `moon`, `planet`, `target` (the thing in the picture, by the profile), `mars`, `jupiter`, `saturn` (the Go to's body), `east`, `west` (the side of the pier), `camera`, `setup` (the kind of thing a tag is for), `dark`, `flat`, `flat_dark` (the kind of calibration run).

### Camera control labels

The camera's controls arrive from the driver with an English label. The page shows `control.<id>` of the language when it has one (`control.exposure_us`, `control.gain`, `control.offset`, `control.usb_bandwidth`, `control.usb_traffic`, `control.usb_speed`, `control.high_bit_depth`) and the driver's label for an id it does not know (the simulator's `sim_*`, anything a new driver adds). A driver that adds a control gets its `control.<id>` in `en.json` (the English label) and in the languages in the same pull request; the unit stays the driver's (`µs`, `%`). English always shows the label the driver sent. The controls carry no option lists (they are sliders and switches), so there are no option labels to translate.

## Translating

1. Copy the keys you will translate from `en.json` into the language file (`es.json` or `fr.json`), or start with the ones the check says are missing. Leave a key out, or `""`, to show the English.
2. **Keep every `{parameter}`** (the names are English; move them where the sentence wants them), **every number and every unit**, and every `<b>`, `<code>` tag. The check fails otherwise, and says which.
3. **Terms that stay in English** (the list below): write them as in English; put `*stars*` around them where the language's decision says italics. The page draws them in italics (`<em lang="en">`).
4. Follow the glossary of decisions below; if a term is not in it, **decide once and add it to the list** in the same pull request, so the next string uses the same word. Do not decide per string.
5. Check the screen: switch the language (Settings, Language, behind the gear in the header; or open `#settings/language`), look at every place the string appears at 320, 360 and desktop width with `qps` (below). French and Spanish run 20 to 30 % longer than English: **shorten the translation before changing the CSS**.
6. `node web/scripts/check-i18n.mjs` must pass.

**The pseudo-locale.** `localStorage.setItem('rf-lang', 'qps')` (a test, or the browser's console) shows every English text accented and about 40 % longer: it is how the fixed screen (ADR 0022) and the narrow phone layout are checked without a translation. It is not offered in the language list.

**Plural categories.** Spanish and French have `one`, `many` (a million or more) and `other`; write `_one` and `_other`, and `_many` only if the text needs it. French counts 0 and 1 as `one`: "0 image", "1 image", "2 images".

## Glossary of decisions

**One list per language.** Decided by the owner (#335, 2026-12-11): these terms stay in English, in italics (`*term*`) where the language has no established word of its own: *stack*, *limb*, *coronagraph*, *flat*, *dark*, *seeing*, *gain*, *binning*. These are translated with the common word where the language has one: Sun, Moon, exposure, filter. Everything below the line is a starting proposal made with the machinery, for the language's native reader to confirm or change before the stage 2 translation starts.

**Italics.** Italic in running text (hints, sentences, the tour, the glossary); plain in short labels (buttons, tab names, field labels), where italics would only look odd. The same in both languages.

### Kept in English (both languages)

| Term | Notes |
|---|---|
| *stack* (noun and verb: "to stack") | in the tour and hints in italics; the file and folder names are English anyway |
| *limb* | the edge of the Sun's or Moon's disc |
| *coronagraph* | |
| *flat*, *dark* (calibration frames) | also *master dark*, *master flat* |
| *seeing* | the steadiness of the air |
| *gain* | |
| *binning* | |
| *offset* (the black level), *clipping*, *histogram*, *H-alpha*, *FITS*, *SER*, *Bayer*, *debayer*, *plate solve*, *meridian flip* | proposal: the glossary page already explains them; confirm each |
| *burst*, *lane*, *HDR* | the app's own words; *lane* is a recording lane |

### Translated

| English | Spanish (es) | French (fr) |
|---|---|---|
| Sun | Sol | Soleil |
| Moon | Luna | Lune |
| planet | planeta | planète |
| exposure | exposición (tiempo de exposición) | pose (temps de pose) *: confirm; "exposition" is also used* |
| filter | filtro | filtre |
| camera | cámara | caméra |
| mount | montura | monture |
| telescope | telescopio | télescope |
| focus (the act), focuser | enfoque, enfocador | mise au point, focuseur |
| recording | grabación | enregistrement |
| frame (one picture of a video) | fotograma | image |
| tab names: Camera, Focus, Aim, Track, Record, More | Cámara, Enfoque, Apuntado, Seguimiento, Grabación, Más | Caméra, Mise au point, Pointage, Suivi, Enregistrement, Plus |
| tracking | seguimiento | suivi |
| guiding | guiado | guidage |
| drive (the storage) | unidad | disque |
| Save, Cancel, Start, Stop | Guardar, Cancelar, Iniciar, Detener | Enregistrer, Annuler, Démarrer, Arrêter |

The tab names above are used by the starter strings in `fr.json`; for Spanish see the Spanish decisions below (the tab names did not change).

### Spanish (es): decisions of the machine translation of 2026-12-14

Translated by machine (a model) in one pass over all of `en.json`, the tour, the glossary and the server's `srv.*` messages, then checked by `check-i18n.mjs` and by looking at every screen at 320, 360 and desktop width. **No native speaker has read it**: the review is open as #452. If you change a word that appears in the table below, change it everywhere (search `es.json`) and edit the table in the same pull request.

**Register.** The informal "tú" form, in the imperative for instructions ("Elige...", "Conecta...", "Pulsa..."), as most apps do; no "usted" and no "vosotros" forms (no "elegid", "pulsad"). Where a sentence can be impersonal, or an infinitive on a button, it is ("Conectar montura", "Guardar"). Buttons and menu items are infinitives, sentences that tell the person what to do are the "tú" imperative. Neutral Latin American vocabulary that a reader in Spain also finds natural: "pulsa" (press, also "toca" for a tap), "equipo" for the computer (not "ordenador" nor "computadora"), "vídeo" with the accent as the RAE writes it, "unidad" for the drive, "ráfaga" for a burst. Decimal comma ("2,5 s", "0,1"); no thousands separator in running text (the page's numbers are formatted by `Intl`), but "65.536" where the English writes 65,536. Quotes are « ». Messages that tell what to do about power, USB, the mount or a recording that stopped are literal and short, and keep the English's order of steps.

**Italics.** `*term*` in running text (hints, tour, glossary, status messages) where the page renders the text through `rich`/`<T>`/`marked`; short labels (a button, a tab, a field) are plain. A text read by `t()` only (an attribute, an `aria-label`, a menu option) cannot show italics, so `es.json` has no asterisks in those keys: the build of the file (see "Tooling" below) removes them.

| English | Spanish | Why |
|---|---|---|
| stack, to stack (noun, verb) | *stack*; "hacer el *stack*", "apilar", "apilado" for the process and the menu names | the owner's decision (#335); the noun stays, the process word "apilado" is the established Spanish word for stacking and is used in titles ("Apilado", "Imágenes apiladas") |
| stacker | *stacker* | the program's name |
| flat, dark, master flat, master dark, flat dark | *flat*, *dark*, *master flat*, *master dark*, *dark* de *flat* | the owner's decision; masculine ("el *dark*", "un *flat*"); the plural is the English one ("los *flats*") |
| gain, offset, binning, seeing, clipping, limb, coronagraph, plate solve / plate solving, lucky imaging | kept in English | the owner's decision (#335) and the proposal in the list above; "unity gain" and "H-alpha" too |
| HCG ("high conversion gain") | "alta ganancia de conversión (HCG)" | the sensor maker's mode name, not the camera's *gain* setting; a native reader may prefer *high conversion gain* |
| histogram | histograma | established word |
| H-alpha, FITS, SER, Bayer, RAM | kept (*Bayer* in italics in running text) | names of formats and of things |
| burst | ráfaga | established photographic word; changed from the proposal in the list above (kept in English) because "ráfaga" is what a camera user says |
| lane, HDR lane | *lane*, *lanes* HDR | the app's own word, no good Spanish equivalent ("carril" suggests a road) |
| frame | fotograma | the list above |
| recording, video | grabación, vídeo | |
| exposure | exposición | |
| Sun, Moon, planet | Sol, Luna, planeta | capitalised for the bodies, as in English |
| mount | montura | |
| pad (the slew pad), slew pad | mando de movimiento | "pad" is the hand controller; the mount's own hand controller is "mando manual" |
| slew, slewing | mover(se), "desplazarse" for the mount's move to a target | "slew" has no one word; "movimiento" for the rail button "Mover" |
| Go to | Ir a | the button and the verb; "Sync" is "Sincronizar" |
| park, parked, unpark | estacionar, estacionada, "quitar el estacionamiento" | neutral between "aparcar" (Spain) and "estacionar" (Latin America), understood in both |
| home (the mount's zero), send home, search home | inicio, "Enviar a inicio", "Buscar inicio" | |
| meridian, meridian flip | meridiano, giro de meridiano | established word; changed from the proposal in the list above (kept in English). "Flip" alone is "giro" |
| pier, pier side | pilar, lado del pilar | |
| tracking, guiding, hold position | seguimiento, guiado, Guiado | the list above; "Guiding" is the guiding state; the button is "Start guiding" (Iniciar el guiado, Démarrer le guidage) |
| calibrate, recalibrate | calibrar, volver a calibrar | |
| dead band | banda muerta | |
| backlash | holgura | the mechanical word for slack in a gear train |
| focuser, focus assist, autofocus | enfocador, asistente de enfoque, enfoque automático | the tab is "Enfoque" |
| filter wheel, flat cover, rotator, cooler | rueda de filtros, cubierta de *flats*, rotador, enfriador | "enfriador" is used for the camera's cooler; the app never switches it by itself (AGENTS.md) |
| optical setup, focal length, image scale, pixel size, sampling | configuración óptica, distancia focal, escala de imagen, tamaño de píxel, muestreo | "under/over-sampled" is "sub/sobremuestreado" |
| prominence, disc, sunspot, filament | protuberancia, disco, mancha solar, filamento | *plage* stays in italics (no word in common use) |
| eclipse words: first contact, totality, annular, partial, greatest eclipse, ephemeris | primer contacto, totalidad, anular, parcial, máximo del eclipse, efeméride | |
| site (the observing place) | ubicación | "sitio" reads as a website |
| clock | reloj | |
| computer (the Pi, the PC) | "el equipo", "el Pi" | the Pi is masculine, as in the starter strings |
| box (the SkyCtl computer: "this box", "the box's clock") | "equipo" ("este equipo", "el equipo"), never "caja" | the owner's decision (2026-12-17); masculine, so a participle, an adjective or a pronoun that follows is masculine too ("abierto", "controlarlo"). "Caja" stays only for a physical box or a screen box ("la línea de tres cajas"). French says "boîtier" |
| Sky (the sky view, its tab) | Cielo (French: Ciel) | |
| drive, SD card, storage | unidad, tarjeta SD, almacenamiento | the list above |
| notice (a message in the status bar) | aviso | |
| raw (data) | en bruto (*raw* once, in the glossary) | |
| stretch | estiramiento ("Estirar" on the rail button) | |
| dismiss | descartar | |
| tour, glossary, guides | recorrido, glosario, guías | |
| live view | vista en directo | |
| rail, chip, widget, HUD overlays | "panel" (the rail), "indicador" (a chip), *widget* kept, "superposición" | |
| under-voltage | subtensión | |
| Still (the long-exposure mode) | Fija ("imagen fija") | |

**Known limits of this translation** (what a reader should look at first): the server's words are terms now (Sol, Luna, este, oeste, see "Terms" above); the ones still English are the free parts of a few messages (a rate name such as `sidereal`, the Go to's target when it is an id the person sent, a sentence quoted inside another such as the calibration error's `{msg}`); a few English texts in the code are made from several keys glued together at run time, and the Spanish keeps the English order of the pieces; a handful of texts may still live in the code as English literals (`i18n-extract.mjs --audit` finds them). Spanish needs the `many` plural category only for millions, so `_one` and `_other` are enough.

**Tooling.** The translation was produced in chunks of about 15 KB from `en.json` and the tour/glossary text; `*...*` marks were removed from the keys that are not rendered through `rich`, `<T>` or `marked`. Rerunning it is not needed: edit `es.json` and run the check.

## How a native review is recorded

A language is released with a machine translation when the owner decides so (Spanish, 2026-12-14); a native reader improves it afterwards. The reader opens the page in the language (a build of the branch, or the Pi), goes through every tab, the guided tour and the glossary, and reads the server messages in the file (`srv.*`, the ones that tell what to do about power, USB, the mount, a recording that stopped first). They list what they changed. The record is a row here, in the pull request that merges the review:

| Language | Date | Reader | What was read | Version / commit | Notes |
|---|---|---|---|---|---|
| Spanish | 2026-12-14 | none yet | all of `es.json` (interface, status messages, tour, glossary, server messages) | machine translated | es: machine translated 2026-12-14, unreviewed, see #452. Readers: add a row here when you have read a part. |
| French | not yet | | | | starter strings only (tab names, the language row, one notice) |

A string changed after the review is listed in the pull request that changes it, and the reader is asked about it before the release.

<!-- BEGIN French (fr): decisions of the machine translation of 2026-12-14. Kept in one block so it merges apart from the other languages. -->
## French (fr)

**State.** The whole page, the guided tour, the glossary and the server messages are translated (`web/src/i18n/fr.json`). By decision of the owner (2026-12-14) it ships machine translated, **without waiting for a native reader**; contributors read it through issue #453. The interface does not say so (no note in the language picker); this page and the manual's Language paragraph do.

**Review log (French):** fr: machine translated 2026-12-14, unreviewed, see #453.

**Register.** *Vous*, the neutral register of software ("Choisissez", "Indiquez", never "tu"); imperative for what to do ("Vérifiez que le télescope et les câbles sont dégagés"); no "nous" except where the English already says "tell us". Messages about power, USB, the mount, a recording that stopped and data safety are kept literal and short.

**Typography** (applied when `fr.json` was made, and to be kept by whoever edits it): a no-break space (U+00A0) before `:` and `%`, between a number and its unit (`10 MB`, `5 s`) and inside « guillemets »; a narrow no-break space (U+202F) before `;` `!` `?`; decimal comma (the page's own numbers already follow the language); the apostrophe is the plain `'`. The check accepts `65 536` (U+202F) for `65,536`.

**Italics.** Kept English terms are written `*stack*` only in texts the page draws with `rich`, `<T>` or `marked` (the tour's step texts, the glossary's definitions and the keys that already use `rich`); everywhere else (`t()`) they are plain, because the asterisks would show.

**The server's parameters.** The words the server puts into a message are terms (`term.<id>`, see "Terms" above): `Sun`, `Moon`, `planet`, `target`, `east`, `west` and `flat dark` were first handled by `srvval.<word>` keys in French; they are `term.*` entries with forms now (`le Soleil`, `la Lune`, `la cible`, `l'est`) and there is one mechanism. A French sentence that takes a body writes `{name_The}` at the start (`Le Soleil est sous l'horizon`) and `{name_the}` after a preposition other than `de` and `à` (`pour le Soleil`); where a noun in front gives the sense, the bare form after it (`l'objet ({noun})`) needs no article.

### Decisions for French

| English | French | Why |
|---|---|---|
| Sun, Moon, planet | Soleil, Lune, planète | common words, capital for the two bodies |
| exposure | exposition ("temps de pose" is not used) | the word of camera software; the owner's list says exposition |
| filter, filter wheel | filtre, roue à filtres | |
| camera | caméra | the word of the astronomy cameras' own software |
| mount | monture | |
| focuser, focus | focuseur, mise au point | focuseur is what French amateurs say; the tab is Mise au point |
| recording, burst | enregistrement, rafale | *burst* is translated: rafale is the established word for a short series of shots |
| frame (video) / picture (display) | image / image | one word; "cadre"/"champ" for the field of view |
| frame (verb: "frame the object") | cadrer | |
| *stack*, *stacking*, *stacker* | stack, stacking, stacker (English, italic where drawn) | the owner's list; the French verb is "stacker" |
| *flat*, *dark*, *master* (flat, dark) | flat, dark, master | the owner's list; "dark de flat" for *flat dark* |
| *gain*, *offset*, *seeing*, *binning* | kept in English | the owner's list and proposals |
| limb | limbe | the French spelling of the same word, so it is not a foreign term |
| coronagraph | coronographe | idem |
| histogram | histogramme | idem |
| clipping | saturation (glossary: "Saturation (clipping)") | the owner's list proposed keeping *clipping*, but "saturation" is the word a user understands in "l'image est saturée : réduisez l'exposition" |
| meridian flip | retournement au méridien | the established French term; the English one was only a proposal |
| plate solve, plate solving | plate solve, plate solving | kept; "résoudre" is used for the button's verb (Résoudre) |
| Go to | Aller à | button and noun ("un Aller à est en cours") |
| Sync | Synchroniser | |
| slew | pointer / pointage | Slew pad = Raquette de pointage; the Aim tab is **Visée** (Pointage was too long for the tab bar) |
| tracking | suivi | |
| guiding | guidage | the button is "Démarrer le guidage" for *Start guiding* |
| home, Send home, Search home | origine, Renvoyer à l'origine, Chercher l'origine | *Search home* makes a new zero: "Chercher", not "Renvoyer" |
| park, parked | parquer, parquée | |
| pier side | côté de la pile | |
| drive (storage) | disque | |
| optical setup | configuration optique | |
| site | lieu | |
| tab names | Caméra, Focus, Visée, Suivi, Prise, Plus | shortened from Mise au point, Pointage and Enregistrement, which the tab bar cut at 320 px and on the desktop in a wide font (Linux, the Pi); the words keep their long form in sentences; the rail says Focus and Pointer |
| Start, Stop, Save, Cancel, Dismiss | Démarrer, Arrêter, Enregistrer, Annuler, Fermer | STOP (the mount's emergency stop) stays "STOP"; the recording's Start button is **Lancer** (one letter less was enough at 320 px with the mode switch) |
| Still / Video (modes) | Photo / Vidéo | "Image fixe" pushed the Start button over at 320 px; *Keep video* is "Vidéo" ("Vidéo seule" was cut on the Start button); the 15 words list says Image fixe, read it as Photo |
| lane | voie (*lane* in the HDR sense) | the owner's list kept *lane*; "voie" is clear and short on a 320 px screen |
| ASCII-like unit `fps` | fps | a unit, kept (the check counts it) |
| Hide controls / Show controls | Masquer / Afficher | "Masquer les commandes" pushed the header over the phone width (463 px on a 412 px phone in a wide font) |
| Snap (a single frame) | Image | "Capturer" squeezed the Start button at 320 px |
| RA / Dec / Alt / Az | AD / Déc / Haut. / Az. | |

**The 15 words that took a decision:** exposition vs pose; clipping (saturation); meridian flip (retournement au méridien); burst (rafale); lane (voie); limb (limbe); focuseur; stack/stacker kept; *Guiding* (Guidage); Home (origine); Park (parquer); *Still* (Photo); *Slew* (pointer); *Go to* (Aller à); *Profile* (Profil; the capital P of the English UI becomes plain Profil).

**Known limits of this translation (to look at when reading it).** (1) Stage 1 left some sentences built from pieces in the code and some English words typed in the code (`on` / `off`, `none`, a few state words): they show in English inside a French sentence; the ones found were made keys (`aimtab.rate_adj_*`, `tracktab.state_*`, `aimtab.outside`), the others are listed by `node web/scripts/i18n-extract.mjs --audit`. (2) A sentence made of several keys (the Aim tab's profile offer, the Track tab's "Guiding needs..." line) is translated so the pieces read in order, but its word order is the English one. (3) Parameters that are free text from the server (`{why}`, `{e}`, `{reason}`) stay English. (4) Nobody has read it: the word choices above are the first thing to review.
<!-- END French (fr) -->

## Not translated, on purpose

The Pi's logs, the session log, the event log, the notes written next to files, the API (field names, values and the English `text` and `error`), the file and folder names, the SER and FITS headers, and the reference documents (`docs/reference`, the ADRs, the project notes). The manual (`docs/guide`) is translated last (#339).
