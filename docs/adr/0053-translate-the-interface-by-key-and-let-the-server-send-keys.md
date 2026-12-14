# 0053. Translate the interface by key, with a small lookup of our own, and let the server send a key and parameters next to its English text

- Status: Accepted (simulators and unit tests only; no native speaker has read a translation yet)
- Date: 2026-12-14
- Issue: #336 (stage 1 of the translation epic #335); stages 2 and 3 (#337, #338) translate, stage 4 (#339) the manuals
- Owner's decisions (2026-12-11, in #335): French and Spanish; astronomical and imaging terms stay in English (in italics where the language has no word of its own); the tests stay in English; one glossary of decisions per language in the repository; nothing machine-translated and forgotten, a native speaker reads each language before release.

## Context

All the text of the page is in the components (about 400 text nodes and 320 labels and hints in 66 components, 34 KB of tour and glossary JSON) and the server writes English sentences for its notices (about 70), its errors (more than 100) and the status bar's sources. 22 of 26 browser specs match English text. The page is a static bundle served by the Pi itself (no network at run time except the Pi), the Pi's CPU and the phone's memory are modest.

## Decision

### 1. The front-end layer is a hand-written lookup (`web/src/i18n/`), not i18next

What we need is small: a key to a string, `{name}` parameters, plurals, numbers and dates through `Intl`, a fallback to English. i18next brings about 15 KB gzipped (more with a plugin for the browser's language and for plurals) and a configuration to keep, and its features we would not use (namespaces, backends that fetch, context, nesting) are the ones that make a bundle and a mistake surface larger. The lookup is about 150 lines, has no dependency, and its rules are the ones the check script (6) knows by heart. `Intl.PluralRules` gives the plural categories of each language.

- **Keys are stable names, never the English sentence** (`more.site.latitude`, `status.usb.trouble`). A key is made once (the conversion script made the first ones from the component and the first words) and is never derived again: a change of wording changes the English value only, so a translation is not lost by an edit that does not change the meaning, and a changed meaning gets a new key.
- **One flat JSON file per language** (`en.json` is the source and the fallback; `es.json`, `fr.json`). `en` is imported into the bundle; the other languages are separate chunks, loaded before the first render only when the language is not English (same origin, served by the Pi like the rest of the bundle; no network beyond it).
- **Parameters** are named, `{count}`, `{name}`, never positional, so a translator can move them. A number given as a parameter is written through `Intl.NumberFormat` of the language, with no thousands grouping (so English reads as it does today) and the decimal separator of the language; a string is inserted as it is.
- **Plurals**: a key with the parameter `count` may have the variants `key_one`, `key_other` (and `_zero`, `_two`, `_few`, `_many` for languages that need them); the category comes from `Intl.PluralRules` of the language, falling back to `_other`.
- **A missing key** falls back to the English text (and to the key itself if even English lacks it), and is logged once in development (`console.warn`, only in `vite dev`). A string with a parameter the language file does not have is a build error (6), not a runtime surprise.
- **Whole sentences**: a sentence built from pieces becomes one key with parameters, because word order differs. A piece that is itself words (a state, a unit name) is a key of its own and goes into the sentence as a parameter, or, where the sentence differs by the state, the sentence has one key per state.
- **Terms that stay in English** are marked by the translator in the string: `*stack*` is drawn in italics (an `<em lang="en">`), and the component `<En>` does the same in code. Which terms are italic in which language is a decision per language in `docs/project/translating.md`, not a feature of the code. (The existing `Term` component is the glossary's "what is this" bubble and is unchanged; the two can be combined: `[[stack]]` in a rich string still opens the bubble.)
- **The language setting** is kept in the browser (`localStorage`, key `rf-lang`: `auto`, `en`, `es` or `fr`), not with the settings the Pi stores for every browser, because a phone and a laptop on the same Pi may be used in different languages. `auto` (the default) reads `navigator.languages` and takes the first language we have, English otherwise. It is chosen in More (Language) and also by a small button in the header, so it is on the first screen for someone who cannot read English. The `<html lang>` follows it. Changing the language needs no reload: the root component subscribes and the whole tree re-renders.
- **Numbers, dates and units** in strings the page formats itself (`toFixed`, `toLocaleTimeString`) go through `fmtNumber` and `fmtTime` of the module (`Intl`, the language of the page). A unit is a part of the translation, not of the code (`{n} MB` stays in the string).

### 2. The server never translates; it sends a key and parameters next to its English text

The API, the logs, the session log, the events and agents stay in English, exactly as today. The additive wire format:

- **Notices** (`status.notices[]`): `{id, level, text, at, acked}` plus **`key`** (string) and **`params`** (object of strings and numbers), both optional (absent on a notice not converted yet).
- **The status error** (`status.error`): the string stays; **`status.error_key`** and **`status.error_params`** are added when the error has a key.
- **An error response** (`{"error": "..."}`): **`key`** and **`params`** are added next to `error`.
- **How an error carries its key through the code.** The engine's commands return `Result<Value, String>` and the string goes through logs, tests and `status.error`, so it stays the plain English string. `msg::keyed(key, params)` returns that string and remembers, by its text, which key and parameters made it (a bounded table, the same text is always the same message); the API (`error_body`) and the engine's `publish` (for `status.error_key`) look the text up. Nothing else in the code changes and nothing sees a marker.
- The English `text` is **produced from the key**: the server's catalog `crates/server/data/messages.en.json` holds the template of every key (`{name}` parameters and the same `_one`/`_other` plural variants), the code calls `msg("key", params)` and takes the text from it. So the English the API shows and the English the page shows when it has no translation are one string, and the catalog is the source of the page's English for these keys (`web/src/i18n/en.json` carries them under `srv.`; the check script (6) compares the two files and fails on a difference). Existing API users see the same text as before: the conversion keeps each sentence identical, and a test reads every converted sentence back.
- **The page translates by key** (`tr(key, params, text)`): the language's `srv.<key>` if there is one, else the text the server sent (the fallback, and what an old page or a script reads). The page never parses the English.
- The language is **not sent to the server**: nothing on the server depends on it, so no header or setting is needed (the browser's `Accept-Language` goes along anyway, ignored). If a server-side translation is ever wanted (an e-mail, a log for a user) it is a new decision.
- **What is converted in this change.** The notices and the error strings that are a literal or a `format!` with plain parameters (about 150 of them); the ones assembled from conditional pieces at run time (a handful of notices, the errors that join a list, and the status errors written as `status.error = Some(..)`) keep their English text only and can be converted one at a time later.
- **What is not converted stays valid**: a notice or error with no key keeps working (the page shows `text`). The conversion is mechanical and may go on in later pull requests, a message at a time, without a flag day. A message with a free-text part that is not ours (an operating-system error, a device's reply) passes it as a parameter that the translation inserts as it is.

### 3. Tests

The browser tests run in English: the Playwright config sets the browser's `locale` to `en-US` (so `auto` gives English) and no spec changes. One small spec per language switches the language, checks a few screens, a plural and one server notice with a test translation, and the pseudo-locale (long and accented, `qps`, available in the language list in development and in the tests only) checks that the fixed screen and the narrow phone layout hold with strings about 40 % longer than English.

### 4. Not decided here

The translations themselves (stages 2 and 3), the manuals (stage 4), and every term's decision beyond those named in the issues (they are added to `docs/project/translating.md` by the stage that needs them, one list per language).

## Consequences

- No new dependency; the bundle grows by the lookup and the language chunks (loaded only when chosen).
- Every new string in the page gets a key in `en.json`; the check script and CI fail on a key used and missing, on a key in `es` or `fr` that `en` lacks, on a parameter that differs, and on a number or unit that disappeared.
- The server keeps its English as a catalog file instead of literals scattered in the code: one place to read, to review and to translate; the cost is an indirection at each converted call site.
- Stage 2 and 3 are file work: fill `es.json` and `fr.json`, run `node web/scripts/check-i18n.mjs`, and read the pages in the language.

## Addendum (2026-12-14): terms, for the words a sentence is made of

**The problem.** The server translated by key but its parameters were English words, so a Spanish sentence read "Sun se perdió" (the `{noun}` of the calibration notices, the body of a Go to, the pier side, the scope of a tag). A word that a translation must translate, and that needs an article or a gender in the sentence, cannot be a free string.

**The mechanism.**

- The server sends a **term id** as the parameter value: `"@sun"`, `"@moon"`, `"@mars"`, `"@east"`... (`msg::term("sun")`). The English `text` on the wire is **unchanged**: the server renders the term from the catalog (`crates/server/data/messages.en.json`), which holds the English forms: `term.sun` = `Sun`, `term.sun.the` = `the Sun`. A value is a term only when it is `@` and an id the catalog has; anything else is plain text.
- The page resolves it in the language of the page, from `term.<id>` (the bare word) and `term.<id>.the` (the word with its article; absent means the bare word) in `en.json`, `es.json`, `fr.json`. The forms are asked for **by the placeholder's name**: `{body}` is the bare form (`Sol`), `{body_the}` the form with its article (`el Sol`), `{body_The}` that capitalised for the start of a sentence (`El Sol`; made by the lookup, so no third entry is kept). The English templates keep saying `{noun}`, or `{name_the}` where the old code passed "the Sun", so the English is byte for byte what it was (a table test in `msg.rs` keeps the old strings). A language that has no entry for a term shows the English word, as before the terms existed.
- The check script understands the suffixes (`{body_The}` is the parameter `body`), and a language that has begun its terms must have every `term.<id>` of the catalog (the `.the` form is optional). The terms live in the catalog and in `en.json` under `term.*` (not `srv.*`); `--sync` copies them.
- Contractions are the translator's problem, and the rule is: **do not put `de` or `a` before a placeholder that can be `el`** (Spanish `de el` and `a el` are `del` and `al`; French has `du`, `au`, `de la`): write the sentence with another preposition ("la posición calculada para {name_the}"), or with the bare form.
- **The camera's control labels** (`Exposure`, `Gain`, `USB bandwidth`...) came from the drivers in English. The page now translates a control by its id (`control.<id>` in the language file) and shows the driver's own label for an id it does not know, so a new driver, or a control the page has not heard of, still works. English always shows the driver's label.

**What is a term and what is not.** A term is a closed set of words the code chooses (the target, the planet, a side of the pier, the kind of thing a tag belongs to). Not terms: names the person typed (a setup, a file), a device's name, an operating-system error, a number, a unit and the calibration kinds `dark` and `flat` (they stay in English by decision #335).

**Compatibility.** `params` is additive and strings only; a value `@id` is new. A script that reads a parameter sees the id, and `text` is what to match on.
