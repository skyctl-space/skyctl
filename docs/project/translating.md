# Translating the interface

RustFlare's page is translated into **Spanish** and **French** (epic #335). English is the source and the fallback. This page is for the person who adds a string, the person who translates, and the person who reads the translation before a release. The decisions behind it are in [ADR 0053](../adr/0053-translate-the-interface-by-key-and-let-the-server-send-keys.md).

**The rule of the owner (2026-12-11):** astronomical and imaging terms stay in English (in italics where the language has no word of its own); a native speaker reads each language before it is released; nothing is machine-translated and forgotten; the tests stay in English.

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
8. Run `node web/scripts/check-i18n.mjs`. It fails when a key is used and missing, and tells you the keys of `en.json` nothing refers to (`--prune` removes them).
9. A new control that a first-time user needs gets a step in `tour.json` or a term in `glossary.json` (see AGENTS.md); their keys come from their ids.
10. User-facing text that the manual quotes (a button's name, a tab's name): when you rename it, update `docs/guide/`.

`node web/scripts/i18n-extract.mjs` lists what is still a literal in `web/src` (`--list`, `--audit`) and `--write --broad` converts what can be converted safely. It is how the page was converted; run it after a larger change to see what slipped through.

## Adding a message to the server

A notice (`self.notice_key("warning", "notice.what_happened", &[("name", name.to_string())])`) and an error (`Err(crate::msg::keyed("error.what", &[]))`) are made from the catalog: add the key and its English template to `crates/server/data/messages.en.json` (`{name}` parameters; `_one` / `_other` variants chosen by a `count` parameter), pass the parameters as strings, and the text is made from them. The unit test `msg::tests::every_key_in_the_code_is_in_the_catalog_with_its_parameters` fails if a key is missing or a template names a parameter the call does not give. Then `node web/scripts/check-i18n.mjs --sync` copies the catalog into `en.json` as `srv.*`. The text of an existing message must not change when it is converted: the API and the logs read it. Messages that carry no key still work: the page shows their English.

A parameter that is free text of someone else's (an operating-system error, a device's reply) is a parameter, and the translation puts it in as it is: keep it at the end of the sentence or between punctuation, so the grammar around it stays right.

## Translating

1. Copy the keys you will translate from `en.json` into the language file (`es.json` or `fr.json`), or start with the ones the check says are missing. Leave a key out, or `""`, to show the English.
2. **Keep every `{parameter}`** (the names are English; move them where the sentence wants them), **every number and every unit**, and every `<b>`, `<code>` tag. The check fails otherwise, and says which.
3. **Terms that stay in English** (the list below): write them as in English; put `*stars*` around them where the language's decision says italics. The page draws them in italics (`<em lang="en">`).
4. Follow the glossary of decisions below; if a term is not in it, **decide once and add it to the list** in the same pull request, so the next string uses the same word. Do not decide per string.
5. Check the screen: switch the language (the **EN / ES / FR** control in the header, or More, Language), look at every place the string appears at 320, 360 and desktop width with `qps` (below). French and Spanish run 20 to 30 % longer than English: **shorten the translation before changing the CSS**.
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

The tab names above are used by the starter strings in `es.json` and `fr.json`; they were written for the tests of the switch and **have not been read by a native speaker**.

## How a native review is recorded

A language is released only when a native speaker has read it. The reader opens the page in the language (a build of the branch, or the Pi), goes through every tab, the guided tour and the glossary, and reads the server messages in the file (`srv.*`, the ones that tell what to do about power, USB, the mount, a recording that stopped first). They list what they changed. The record is a row here, in the pull request that merges the review:

| Language | Date | Reader | What was read | Version / commit | Notes |
|---|---|---|---|---|---|
| Spanish | not yet | | | | starter strings only (tab names, the language row, one notice) |
| French | not yet | | | | starter strings only (tab names, the language row, one notice) |

A string changed after the review is listed in the pull request that changes it, and the reader is asked about it before the release.

<!-- BEGIN French (fr): decisions of the machine translation of 2026-12-14. Kept in one block so it merges apart from the other languages. -->
## French (fr)

**State.** The whole page, the guided tour, the glossary and the server messages are translated (`web/src/i18n/fr.json`). By decision of the owner (2026-12-14) it ships machine translated, **without waiting for a native reader**; contributors read it through issue #453. The interface does not say so (no note in the language picker); this page and the manual's Language paragraph do.

**Review log (French):** fr: machine translated 2026-12-14, unreviewed, see #453.

**Register.** *Vous*, the neutral register of software ("Choisissez", "Indiquez", never "tu"); imperative for what to do ("Vérifiez que le télescope et les câbles sont dégagés"); no "nous" except where the English already says "tell us". Messages about power, USB, the mount, a recording that stopped and data safety are kept literal and short.

**Typography** (applied when `fr.json` was made, and to be kept by whoever edits it): a no-break space (U+00A0) before `:` and `%`, between a number and its unit (`10 MB`, `5 s`) and inside « guillemets »; a narrow no-break space (U+202F) before `;` `!` `?`; decimal comma (the page's own numbers already follow the language); the apostrophe is the plain `'`. The check accepts `65 536` (U+202F) for `65,536`.

**Italics.** Kept English terms are written `*stack*` only in texts the page draws with `rich`, `<T>` or `marked` (the tour's step texts, the glossary's definitions and the keys that already use `rich`); everywhere else (`t()`) they are plain, because the asterisks would show.

**The server's parameters.** The few English words the server puts into a message as parameters (`Sun`, `Moon`, `planet`, `target`, `east`, `west`, `flat dark`) are translated by `srvval.<word>` keys (`en.json` has them as themselves, `fr.json` as the French word); `tr()` applies them. A French sentence that takes one writes it after a noun so no article or gender is needed: "l'objet ({noun})".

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
| guiding | guidage | "Maintenir la position" for *Hold position* |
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

**The 15 words that took a decision:** exposition vs pose; clipping (saturation); meridian flip (retournement au méridien); burst (rafale); lane (voie); limb (limbe); focuseur; stack/stacker kept; *Hold position* (Maintenir la position); Home (origine); Park (parquer); *Still* (Photo); *Slew* (pointer); *Go to* (Aller à); *Profile* (Profil; the capital P of the English UI becomes plain Profil).

**Known limits of this translation (to look at when reading it).** (1) Stage 1 left some sentences built from pieces in the code and some English words typed in the code (`on` / `off`, `none`, a few state words): they show in English inside a French sentence; the ones found were made keys (`aimtab.rate_adj_*`, `tracktab.state_*`, `aimtab.outside`), the others are listed by `node web/scripts/i18n-extract.mjs --audit`. (2) A sentence made of several keys (the Aim tab's profile offer, the Track tab's "Hold position needs..." line) is translated so the pieces read in order, but its word order is the English one. (3) Parameters that are free text from the server (`{why}`, `{e}`, `{reason}`) stay English. (4) Nobody has read it: the word choices above are the first thing to review.
<!-- END French (fr) -->

## Not translated, on purpose

The Pi's logs, the session log, the event log, the notes written next to files, the API (field names, values and the English `text` and `error`), the file and folder names, the SER and FITS headers, and the reference documents (`docs/reference`, the ADRs, the project notes). The manual (`docs/guide`) is translated last (#339).
