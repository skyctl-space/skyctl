# The file manager and storage devices: copy and move between drives (design, 2026-12-28)

<!-- rustflare-legacy:file: names the drive folder `rustflare/` that an older drive keeps for good (AGENTS.md, storage::capture_folder) -->

Status: **accepted by the owner on 2026-12-28** (decisions in section 6, rules in [ADR 0096](../adr/0096-copying-and-moving-between-drives-is-one-checked-server-job.md)). Design only: nothing here is built, and nothing has run on a Nightbase box or a Pi. The mockups are in [mockups-fm-storage-2026-12-28/](mockups-fm-storage-2026-12-28/) (each screen at phone 390 x 844 and desktop 1180 x 820, made by `gen.py` and `render.mjs`). Every name, id, size and folder in them is invented.

What the owner asked for (2026-12-28): from the app, with no console, see every storage device and its free space; browse days and sessions; select recordings, stacks, darks and flats; **copy or move them to another device** with progress, a cancel and a check (size and checksum); free space checked first; FAT32's 4 GB limit handled; a safe eject at the end; nothing that deletes the source before its copy is checked; and change which device is the capture drive. SkyCtl will also run on Nightbase boxes (the ASIAIR Plus CM4 and RK3568, plain Raspberry Pis), which have an internal ext4 data partition at `/srv/data` (about 22 GB on a CM4) beside any USB drives.

Read with: [ADR 0021](../adr/0021-use-profiles.md) (greyed with a reason), [0022](../adr/0022-fixed-view-and-overlay-chips.md) (fixed screen), [0031](../adr/0031-name-files-in-local-time.md) (names are local), [0033](../adr/0033-keep-only-the-master-of-flats-and-darks.md) (masters), [0056](../adr/0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md) (Settings), [0078](../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md) (what the status bar says), [proposal-file-layout.md](proposal-file-layout.md), [docs/guide/record.md, Files](../guide/record.md#files-file-manager), `web/src/components/FileManager.tsx`, `Storage.tsx`, `crates/server/src/storage.rs`.

## 1. Critique of today's file manager

Files is a full-screen dialog opened from the header (`FileManagerScreen`), showing **the capture drive only**, one folder at a time, with a folder tree on a wide screen. Where the files are saved, and ejecting, live elsewhere: Settings > Storage (`StorageSettings`).

### What works (keep it)

- **It never blocks on a busy drive.** A late listing keeps the last answer on the screen with its age (*Updated 40 s ago*), folder totals say *not counted* rather than a false 0, and they wait for the recording to end (`totals_paused`). The new device list must behave the same way.
- **Deleting a whole day is two steps with a real summary** (files, size, recordings not stacked yet, masters), a stronger warning for today's folder, and server-side refusals while anything uses it. This is the model for every destructive step below.
- **The layout explains itself** (`<day>/<target>_<camera>_<setup>/`, `catalog.json`, `stacks/<day>/`, `calibration/<camera>/`), and the screen leans on it: target, camera and setup chips, the hour chips, the stack grid with grades, *Best bursts*, the note under every old `...Z` name.
- **Downloads give way to the recording** (throttled while recording), and a big selection is prepared by the server (a token), not built into a URL.
- **The drive is remembered by its filesystem UUID** and the folder inside it (`data_dir_uuid`, `data_dir_rel`), so a different mount name does not lose it; a pulled drive's read-only state is explained (`drive_trouble`).

### What is missing or wrong

1. **One device only.** The root crumb is *Captures*: there is no way to see the internal data partition and a USB drive side by side, or to browse a drive that is not the capture drive. On a Nightbase box with 22 GB inside, filling up is the normal case, and today's only answer is the console.
2. **The only way off the box is the browser.** *Download .tar* streams through the phone or laptop over Wi-Fi: hours for a night of video, and a phone cannot hold it. There is no box-side copy, so there is no move either.
3. **Storage is split in two places.** Free space and browsing are in Files; choosing the capture drive, the reserve and **Eject** are in Settings > Storage, behind a `<select>` that lists drives as one line of text each. A person who has just freed space in Files has to know to go to Settings to eject.
4. **Changing the capture drive leaves the darks and flats behind.** The calibration library lives in the capture folder; after *Use this drive* the next stacks find no master, and nothing says so at the moment of the choice.
5. **The toolbar is a wall on a phone.** Filter, search, sort, best/worst, select poor, measure, best bursts, select all, check N recordings, download folder, export with calibration: up to eleven controls that wrap, and hints that appear inside the bar move the list down (against the spirit of ADR 0022, inside the dialog).
6. **Deleting a selection runs in the page**, one `POST /api/files/delete` after another; closing the page half way leaves half done, and nothing on the server knows it was one operation.
7. **Literal English in `FileManager.tsx`** against ADR 0053: template strings such as `` `Check ${plural(...)}` ``, `` `Delete ${plural(...)}…` ``, `` `Copied ${r.copied} calibration ...` ``, the search result line, the re-stack question built from pieces, `'SER'` and `gain ${...}`. To fix in the build, whatever is decided here.
8. **Free space is shown for the capture drive only**, as a word in the summary line; there is no bar and no other device.

## 2. The proposal

### 2.1 Where it lives

**Files gains Places.** The first crumb of Files is **Places** (all storage devices); the second is the device; then the folders inside its SkyCtl folder. Files opens where it was last (as today, on the capture drive by default), so the common case (look at tonight's recordings) is unchanged.

- **Phone:** *Places › Internal data › 2026-12-27*. Places is a list of device cards ([01-places-phone](mockups-fm-storage-2026-12-28/01-places-phone.png)).
- **Desktop:** a fixed left column holds the device cards (compact) and, under the selected device, its folder tree; the right side is the list ([01-places-desktop](mockups-fm-storage-2026-12-28/01-places-desktop.png), [02-browse-desktop](mockups-fm-storage-2026-12-28/02-browse-desktop.png)).
- **A fixed job line** under the Files header, 46 px in every state, says the capture drive when idle and the running copy or move otherwise ([04-progress](mockups-fm-storage-2026-12-28/04-progress-phone.png)). It never comes and goes, so nothing below it moves.
- **Settings > Storage keeps** the reserve, direct I/O and a summary of the capture drive with a button that opens **the same** *Record to ...* sheet as Places (one component, two doors). Eject moves to the device cards; Settings links to them.

### 2.2 A device card

Name (the filesystem label; *Internal data* for the box's own data partition), what it is (*Built in*, *USB 3*, *USB 2*), filesystem, size, a short form of its id, a used/free bar, the free space, and the SkyCtl folder it has (*Recordings in `skyctl/` · 340 GB*, *Recordings in `rustflare/` (from before the rename, kept as it is)*, *No SkyCtl folder yet: a copy makes `skyctl/`*). Badges, one word each: **CAPTURE**, **4 GB FILE LIMIT** (FAT32), **READ-ONLY**, **COPYING**, **EJECTED**. Buttons: **Open**, **Use for captures…** (not on the capture drive, not on a read-only one), **Eject…** (removable drives; a built-in one says *Built in: nothing to eject* instead of a button that could never work).

Which devices are listed: what `Storage::candidates()` lists today (the internal data folder, removable mounts under `/media`, `/mnt`, `/run/media`, other fixed partitions), plus read-only mounts (listed as sources, never as destinations). The system disk or SD card is listed **only where it already is a capture place** (the default data folder on a plain Pi). On a Nightbase box the internal device is `/srv/data`.

**Network shares are out of scope.** A later section of Places (*Network places*, an SMB or NFS mount) would reuse the job below with its own identity rule (server and share name, not a UUID); nothing is drawn for it now (DESIGN.md: nothing "coming soon" as a control).

### 2.3 Browse and select

Inside a device, the list is today's list (days, session folders, `stacks`, `calibration`, `logs`) with today's chips and grid. Two changes:

- A **Show** chip row: *All · Recordings · Stacks · Darks and flats*, so a selection of one kind is two taps ([02-browse-phone](mockups-fm-storage-2026-12-28/02-browse-phone.png)).
- The **selection footer** says what is selected (*2 selected · 12.3 GB · 19 files*) and holds **Copy to…** (the one ember button), **Move to…**, **Download .tar** and **Delete…**. The rest of today's toolbar (measure, best bursts, check, export) moves into a *More* menu at the right of the Show row, so the bar has a fixed height.

**What one item is** (the unit that is copied, checked and, for a move, deleted together): a recording is its `.ser` or `.fits`, its `.json` note and any `_part2`, `_part3`... pieces; a stack is its FITS and its manifest entry (the thumbnail is made again); a calibration master is its `_master.fits` and `.json` (and its frames, if *keep frames* was on); a session folder is everything in it, including `catalog.json`. Day folders at the top of a device can be ticked for a copy or a move (today they cannot, only deleted from their own button).

### 2.4 Copy and move: the dialog

One sheet (phone) or dialog (desktop), [03-copy-phone](mockups-fm-storage-2026-12-28/03-copy-phone.png), [03-move-desktop](mockups-fm-storage-2026-12-28/03-move-desktop.png):

1. **Copy | Move**, a segmented control; Copy first.
2. **To**: every other device, each with its free space and the free space after, or greyed with its reason under it (*Read-only: nothing can be written to it*, *FAT32 holds no file over 4 GB: seq_221030.ser is 4.6 GB*, *Not enough room: needs 62.4 GB, has 58.1 GB*). The device the items are on is not offered.
3. **With them**: *Their stacks* (on by default; moved with them in a move) and *The darks and flats their catalogs name* (on by default; **always copied, never moved** while any recording left on the source still names them).
4. **Checks**, written as a list with a mark and a word each: room; where it lands; same names already there; *no recording now, and none planned in the next N h*; for a move, *the originals are deleted one recording at a time, only after its copy is read back and matches*; and an estimate (*27 files · about 8 min*).
5. One primary button that says what it does: **Copy 2 folders · 12.6 GB**, **Move 2 folders · 12.6 GB**.

The dialog asks the server for a **plan** (below); the checks and the numbers are the server's, never computed in the page. Pressing the button starts the plan by its token, so what runs is exactly what was shown.

### 2.5 Where a copy lands (the folder rule holds)

- On the destination, the job writes into **the one SkyCtl folder of that drive**: `storage::capture_folder(<mount>)` (its `rustflare/` when it has one, otherwise `skyctl/`, made if missing). It never makes a second folder on a drive and never renames one, so one drive's recordings are never split over two folders.
- Inside it, **the relative path is kept**: `2026-12-27/jupiter_ASI462MC_c8-barlow2x/burst_213405_001.ser` lands at the same path; stacks at `stacks/2026-12-27/...`; masters at `calibration/<camera>/darks|flats/...`. So `catalog.json` (`../../calibration/...`) and the stacker's manifest (paths relative to the storage root) stay right without being rewritten.
- **Names are never changed.** Local names stay local, old `...Z` names stay as they are (ADR 0031): nothing parses or rewrites a time.
- **Modification times are kept** (the stacker skips a recording whose stack exists and is newer; a copy that made the recording newer than its stack would make the stacker stack it again).
- **The same path already on the destination:** same size and same checksum: skipped and counted (*1 stack is already there and identical: skipped*); different: that item is refused and listed, never overwritten, never renamed (decision 2).
- **The stacker's manifest:** stacks that are copied get their entries added to the destination's `stacks/manifest.json` and `manifest.jsonl` through the stacker's own writer (`write_manifest`: temporary file, flush, rename, the log first); a move removes them from the source's after the stacks are deleted. A recording moved without its stacks leaves a stack whose source is gone, which the file manager already shows (`source_gone`).

### 2.6 Progress, cancel, done

- **The job line** shows *Copying to FIELD SSD · 42 %* with a bar and one line of numbers. Tapping it opens the job page: one big number, the bar, *5.3 of 12.6 GB · 4 of 27 files checked · 41 MB/s · about 4 min left*, and the items with their state (*checked ✓*, *checking 70 %*, *copying 35 %*, *waiting*) ([04-progress-phone](mockups-fm-storage-2026-12-28/04-progress-phone.png), [04-progress-desktop](mockups-fm-storage-2026-12-28/04-progress-desktop.png)).
- It runs on the box: the page can close; another phone sees the same job.
- **Stop copying…** asks once, in place, saying what stays where: *The 4 files already checked stay on FIELD SSD. The file being copied is removed. Nothing is deleted from Internal data.* (For a move: *The 5 recordings already moved stay on FIELD SSD and are gone from Internal data; the rest stay on Internal data.*)
- **Done** ([05-done-phone](mockups-fm-storage-2026-12-28/05-done-phone.png), [05-done-desktop](mockups-fm-storage-2026-12-28/05-done-desktop.png)): *Copied and checked* (or *Moved and checked*), the count, the size and the time; every file read back and matched; what was skipped; what was freed on the source (a move); that the stacker's list was updated on both drives; and where the record of checksums is. Buttons: **Eject FIELD SSD** (primary: it is the usual next step), **Show on FIELD SSD**, **Close**.
- The status bar (ADR 0078: no countdown, one sentence) says *Copying to FIELD SSD* as good-to-know with **Open in Files**; then *Copied and checked: 12.6 GB on FIELD SSD* for five minutes, or a warning when the job pauses for a problem.

### 2.7 During a recording

**A copy or move never runs while a recording runs** (it competes with the recorder for the drive and the USB bus; on a Pi 5 a drive and a camera on one controller already dropped off the bus, issue #105).

- In Files, **Copy to…** and **Move to…** are greyed, dashed, with the reason written under them: *Not while recording: a copy competes with the recorder for the drive and the USB bus.* Delete stays off as today. Download stays on, throttled as today ([06-recording-phone](mockups-fm-storage-2026-12-28/06-recording-phone.png)).
- **A recording that starts while a job runs is never held back.** The job pauses itself between two blocks (the engine says a recording starts; the job checks before every block), and carries on by itself when the recording, its writing and its stacking are done (*Paused for the recording*). The same for a deep-sky run and a recording plan, and a Move asks first when a plan is due to start before the estimate ends (*none planned in the next 2 h*).
- The stacker: the job runs at idle I/O priority beside it, and never edits the manifest while the stacker writes it (it asks the stacker, decision 8).

### 2.8 The capture drive

**Use for captures…** on a card opens *Record to <name>* ([07-capture-phone](mockups-fm-storage-2026-12-28/07-capture-phone.png), [07-capture-desktop](mockups-fm-storage-2026-12-28/07-capture-desktop.png)):

- which folder will be used, by the folder rule (*this drive already has `rustflare/` from before the rename, so it keeps using it; nothing is renamed or moved, and no second folder is made*);
- the filesystem and the link, as checks (*exFAT: no 4 GB limit · USB 3*); FAT32 is a warning (*files split at 4 GB*), ext4 a warning about laptops (*not read by Windows or a Mac without extra software*), read-only is not offered;
- that what is on the old drive stays there and is still in Places;
- **Copy the darks and flats library to <name>** (on by default, with its count and size, identical ones skipped): this runs as a copy job right after the switch, so the next stack finds its masters.

The button is greyed during a recording, with that reason, as today. Behind it is today's `PUT /api/storage` (`select_as`: writable check, UUID and relative folder saved).

### 2.9 Eject

**Eject…** on a card asks once, with what is true now (*Nothing is using it: no copy, no download, not the capture drive*; *what is in memory is written, then it is unmounted and the port is switched off*), then the card becomes **EJECTED · Safe to unplug** until the drive is pulled ([08-eject-phone](mockups-fm-storage-2026-12-28/08-eject-phone.png), [08-eject-desktop](mockups-fm-storage-2026-12-28/08-eject-desktop.png)). Eject is greyed, with the reason under it, while a recording, a copy, a download or the stacker uses the drive. Ejecting the capture drive is allowed between recordings (as today); Start then says *Drive not available* with the reason until it is back or another place is chosen.

## 3. The server job

**The server owns the operation.** A page asks for a plan, starts it, and reads its state; it never copies, checks or deletes anything itself. The job is not in the engine (the engine owns the hardware; this is file I/O): it is a worker thread of its own (`crates/server/src/transfer.rs`), one job at a time, that asks the engine's status whether a recording runs before every block.

### 3.1 Identity: never a guess about which drive is which

- A device is named by **its filesystem UUID** (`/dev/disk/by-uuid`, as `storage::uuid_of`; FAT and exFAT have an 8-digit volume serial such as `4F2A-91C3`, ext4 a full UUID), **plus** the partition size in bytes and, where udev has it, the USB serial of the disk (`ID_SERIAL_SHORT`). The plan stores all three and the relative SkyCtl folder; the job checks all of them before each file and after any pause.
- The mount point is only where it is now: never stored as the identity, never trusted after a pause (the desktop mounts a drive as `/media/<user>/<LABEL>1` when a stale mount point is left over).
- **Two mounted filesystems with the same UUID** (a cloned drive) cannot be told apart: the plan refuses that pair and says so (*Two drives have the same id 4F2A-91C3: unplug one*).
- A device with no UUID (a bind mount, a folder on the system disk) is named by its path and its `st_dev`; it is a fixed device by definition.

### 3.2 Routes (all in `crates/server/data/api-routes.json`, with their safety tags)

| Method and path | Tag | What it does |
|---|---|---|
| `GET /api/storage/devices` | `read` | Every device: `id` (UUID or path), `label`, `kind` (`internal`, `usb`, `sd_card`, `fixed`), `fstype`, `total`, `free`, `read_only`, `problem`, `capture` (bool), `folder` (`skyctl`, `rustflare` or null), `folder_used`, `max_file_bytes`, `link_mbps`, `removable`, `in_use_by` (`recording`, `transfer`, `download`, `stacker`). Answers from its last reading with `stale`/`age_s` when a drive is busy, like `/api/storage`. |
| `GET /api/files/list?device=<id>&path=` | `read` | Today's listing with an optional `device` (default: the capture drive). Same for `/api/files/search`, `/stats`, `/archive` and `/files/*path` (`?device=`). |
| `POST /api/transfer/plan` | `read` | Body `{op: "copy"|"move", from: {device, paths[]}, to: {device}, with_stacks, with_calibration}`. Changes nothing. Answers `{token, units[], files, bytes, needed_bytes, free, free_after, lands_in, skipped[], refused[{path, reason_key}], checks[{key, level: ok|warn|block, params}], estimate_s}`. A token is valid for 10 minutes and only while nothing it read has changed (sizes and modification times of the sources, the destination's free space within a margin). |
| `POST /api/transfer/copy` | `session` | Body `{token}`: starts the planned copy. Refused while a recording runs (409 `error.transfer.recording`), while another job exists (409), or with a stale token (409, the page plans again). |
| `POST /api/transfer/move` | `destructive` | Body `{token, confirm: true}`: the same for a move (it deletes the sources after their check). |
| `GET /api/transfer` | `read` | The job in full: state, reason, counters, the items with their state, the last error; and the last 20 finished jobs. |
| `POST /api/transfer/cancel` | `session` | Stops after the current block; removes the unfinished file; keeps what was checked. |
| `POST /api/transfer/resume` | `session` | After a pause for a problem or a restart: checks identity, re-checks what was checked (3.4), carries on. |
| `PUT /api/storage` | `session` (exists) | Also accepts `{device}`; `with_calibration: true` queues the library copy. |
| `POST /api/storage/eject` | `session` (exists) | Also accepts `{device}`; refused while `in_use_by` is set, with the reason. |

`/api/status` gains a small `transfer` object for the job line and the status bar: `{id, op, state, reason_key, from_label, to_label, bytes_done, bytes_total, files_checked, files_total, rate_bytes_s, eta_s}` (null when there is no job). Server texts go through `messages.en.json` keys (`transfer.paused_unplugged`, ...), ADR 0053.

### 3.3 States

```
planned --start--> running --(all units done)--> done | done_with_problems
running --(recording starts)--> paused(recording) --(recording, writing, stacking end)--> running
running --(device gone | read-only | full | identity changed)--> paused(<reason>) --resume--> running
running/paused --cancel--> cancelled
(boot with a job file that was running or paused) --> interrupted --resume--> running | --cancel--> cancelled
running --(an error we cannot name)--> failed (sources untouched beyond what was already moved and checked)
```

Inside `running`, each file goes `waiting → copying → flushing → checking → checked` and, for a move, each **unit** goes `all files checked → source deleted`. `reason_key` is one of `recording`, `device_gone` (which one), `read_only`, `full`, `restart`, `identity_changed`.

### 3.4 How one file is copied and checked

1. Re-check that the source and the destination are the devices of the plan (3.1), and that the source file's size and modification time are those of the plan.
2. Read the source in blocks (8 MiB), hash as it reads, and write to `<dest dir>/.<name>.skyctl-part` (same folder, so the final rename is atomic on that filesystem). Idle I/O priority (`ioprio IDLE` / `ionice -c3` equivalent) and a pause check between blocks.
3. `fsync` the file and its folder.
4. **Read it back from the drive, not from memory** (drop it from the page cache with `posix_fadvise(DONTNEED)` after the `fsync`, or read with `O_DIRECT` where the filesystem allows), hash it, compare with the source's hash and size.
5. Match: rename to the final name **without replacing** (`renameat2(RENAME_NOREPLACE)` where the filesystem supports it, otherwise check-then-rename under the job's lock: the job is the only writer of that folder while it runs), set the modification time, `fsync` the folder, write the state to the journal. Mismatch: delete the part file, copy once more; a second mismatch marks the file failed, keeps the source, and the job carries on with the next unit (the unit is not deleted from the source in a move). Done then reads *done_with_problems* and suggests another drive ([06-errors-desktop](mockups-fm-storage-2026-12-28/06-errors-desktop.png), *A copy did not match*).
6. A move deletes a unit's source files only when **every** file of the unit is checked, then `fsync`s the source folder and journals it. Day and session folders left empty are removed; `stacks`, `calibration` and `logs` never.

The checksum is BLAKE3 by default (decision 4): cryptographic, fast on ARM with NEON, and checkable on a laptop with `b3sum`. Each finished job writes a record on the destination, `<folder>/logs/transfers/<local stamp>.json` (op, devices by id, each file with size and checksum, the result), and an event line.

### 3.5 Persistence and restart

- **The journal is on the box's own disk**, in the state folder beside the settings (not on either drive: a drive can be unplugged mid-job): `transfer/<id>.json`, written by temporary file, `fsync`, rename, after every state change of a file or a unit.
- At start-up a job file that was `running` or `paused` becomes `interrupted`; nothing resumes by itself (decision 6). The status bar says *A copy was interrupted by a restart* with **Open in Files**.
- **Resume** never trusts the journal alone: it checks both devices' identity, deletes any `.skyctl-part` file of this job, and **re-checks every file the journal says was checked but whose unit's source is not yet deleted** (hash the destination again) before deleting anything. Then it carries on from the first file not checked. A file is never resumed from an offset (simpler, and a cut write on FAT or exFAT is not trustworthy); a 4 GB file is simply copied again.
- `.skyctl-part` files left by a job that was abandoned are swept by the next job on that drive, and are hidden from the file listing.

### 3.6 Events (`events.jsonl`)

`transfer_planned`, `transfer_started` (op, from, to by id, files, bytes), `transfer_paused` (reason), `transfer_resumed`, `transfer_interrupted` (at boot), `transfer_file_mismatch` (path, try), `transfer_unit_moved` (path, files, bytes), `transfer_done` (files, bytes, seconds, skipped, failed), `transfer_cancelled`, `transfer_failed` (error). Each carries the job id; paths are relative to the SkyCtl folder (no mount points, which name the user).

### 3.7 Failure cases

| What happens | What the job does | What the person sees |
|---|---|---|
| **The destination is unplugged mid-copy** | The write or `fsync` fails (EIO, ENODEV) or the mount's device is gone; the job stops at once, keeps the journal, pauses with `device_gone`. Nothing on the source was deleted for an unfinished unit. | *Paused: FIELD SSD was unplugged*; what is on it and checked; *the files not checked yet will be copied again*; Resume greyed with *Resume needs FIELD SSD plugged in* ([06-unplugged-phone](mockups-fm-storage-2026-12-28/06-unplugged-phone.png)). |
| **The source is unplugged mid-move** | Same pause. Units whose source was already deleted are on the destination, checked; the others are untouched. | *Paused: OLD ARCHIVE was unplugged*, with the counts. |
| **The drive comes back** | Found by its UUID whatever its new mount point; identity re-checked; the job stays paused until Resume (a person may have unplugged it on purpose). | *FIELD SSD is back: Resume*. |
| **It comes back read-only** (a FAT or exFAT pulled without ejecting) | Detected from the mount options (`drive_trouble`); the job stays paused with `read_only`. | *FIELD SSD came back read-only: its filesystem needs a check*; how to check it; a *Check and repair* action once its own issue is built (decision 12). |
| **The destination fills up** (something else wrote to it, or cluster overhead) | ENOSPC: the part file is deleted, pause with `full` and the bytes still to copy. | *FIELD SSD is full*, what is left, *Open FIELD SSD* and *Resume*. |
| **Not enough room before it starts** | The plan counts each file rounded up to the drive's cluster size, plus a margin (1 % or 256 MB, the larger), plus the reserve when the destination is an internal disk (`reserve_bytes`; 2 GB on Nightbase's `/srv/data`, decision 13). | The destination is greyed in the dialog with *needs X, has Y*. |
| **FAT32 and a file over 4 GiB − 1** | The plan refuses those units (`max_file_bytes`); nothing is split (decision 3). | Greyed destination with the file named; *Leave it out* or another drive. |
| **A recording starts** | Pause with `recording` between blocks; resumes by itself after the recording, its writing and its stacking. | *Paused for the recording*. |
| **A power cut or a crash** | The journal says how far it was; at boot the job is `interrupted`; Resume re-checks (3.5). A FAT or exFAT destination may come back dirty or read-only: the read-only case above. | *The box restarted during a copy*: Resume or Stop. |
| **A file changed or vanished since the plan** | Size or modification time differ: that unit is skipped and listed, never copied half-new. | In the Done list. |
| **The same id on two drives** | The plan refuses the pair. | *Two drives have the same id*. |

## 4. What this does not change

- Downloads (`.tar`, selection by token, throttled while recording) stay as they are, beside Copy.
- Deleting a day folder keeps its two steps and its refusals. (Deleting a selection should become a server job like this one; a separate change.)
- Export with calibration (`POST /api/catalog/export`) stays for a folder that leaves the box on its own; a copy with *darks and flats* does not need it, because the library lands at the same relative path.
- The stacker, the recorder and the layout are not changed; the job only reads and writes files in their layout.

## 5. Build order (each step useful alone)

1. `GET /api/storage/devices` and `?device=` on the listing routes; Places in Files (read-only: browse any device). Settings > Storage points at it.
2. The transfer job for **copy** (plan, copy, cancel, journal, check, events, status), the dialog and the job line.
3. **Move** (deleting sources per unit, the stacker's manifest on both drives).
4. *Record to ...* with the library copy; Eject on the cards.
5. `docs/guide/record.md` and `api.md` updated with each step (the rules are [ADR 0096](../adr/0096-copying-and-moving-between-drives-is-one-checked-server-job.md), written before step 2).

Tests: unit tests on a temporary folder for the plan (cluster rounding, FAT limit, same path identical or not), the landing rule (`rustflare/` kept, `skyctl/` made), the journal and resume (a part file left, a checked file whose destination was changed behind the job's back); a fake "device gone" by removing the destination folder mid-copy; Playwright on the simulators with two data folders standing in for two drives (a `test`-tagged route can make one "unplug"). Nothing here has run on a Nightbase box, a Pi or a real drive pulled mid-copy: those are hardware-checklist items.

## 6. Decisions (owner, 2026-12-28)

The owner answered all 22 questions of the first version of this document on 2026-12-28 and took the recommendation on each. The rules of the job are recorded in [ADR 0096](../adr/0096-copying-and-moving-between-drives-is-one-checked-server-job.md). No question is open.

| # | Question | Decision |
|---|---|---|
| 1 | Where it lives | Files gains **Places**; Settings > Storage keeps the reserve and direct I/O and opens the same capture-drive sheet. |
| 2 | Same path on the destination, different contents | **Refuse that item and list it**; never overwrite, never rename. An identical file (same size and checksum) is skipped and counted. |
| 3 | FAT32 and a file over 4 GiB - 1 | **Refuse with the reason**; nothing is split. Splitting into `_partN` only if asked later. |
| 4 | The checksum | **BLAKE3.** |
| 5 | Read every file back after writing | **Always**, from the drive and not from memory; there is no unchecked mode. |
| 6 | After a restart or a power cut | **Wait for Resume** (state `interrupted`, a status-bar message); nothing resumes by itself. |
| 7 | A recording starts during a copy | The copy **pauses itself** and carries on after the recording, its writing and its stacking; Start is never held back. |
| 8 | The stacker during a copy | **Side by side**, the job at idle I/O priority; the stacker's manifest is edited only through the stacker. |
| 9 | Darks and flats in a move | **Copied, never moved**, while any recording left on the source names them. |
| 10 | Stacks with their recordings | **On by default, and moved with them** in a move. |
| 11 | Cancel | **Keeps what was checked** on the destination; no rollback. |
| 12 | A drive that comes back read-only | A *Check and repair* action (fsck through a narrow helper) is **its own issue**; until then the job waits and says how to check the drive. |
| 13 | The reserve on Nightbase's `/srv/data` | **2 GB.** |
| 14 | More than one job | **One at a time**, no queue. |
| 15 | Logs | **Copy only**, never move, never today's open log files. |
| 16 | Day folders | **Can be ticked** for copy and move; Delete of a day keeps its own two-step button. |
| 17 | The active darks and flats per camera after the capture drive changes | **Re-point them** to the copied library in the same step (check first how they are referenced). |
| 18 | NTFS | **As the system mounts it** (read-only: a source only); no NTFS rule of our own. |
| 19 | The status bar during a job | **One good-to-know line**, *Copying to <drive>*, no percentage (ADR 0078). |
| 20 | A record of checksums on the destination | **Yes**: `<folder>/logs/transfers/<local stamp>.json`. |
| 21 | Network places (SMB, NFS) | **Later**, a separate design after the decision on serving files over SMB. |
| 22 | An ADR for the job's rules | **Yes, before the copy job is built**: [ADR 0096](../adr/0096-copying-and-moving-between-drives-is-one-checked-server-job.md). |
| 23 | Which screen Files opens on (asked after the build) | **Browse of the capture drive**, as built; Places is one tap away. |
| 24 | Darks, flats and logs in a move (asked after the build) | **Always copied, never deleted from the source**, as built; this makes row 9 stricter (it no longer waits for the recordings left behind to stop naming them). |
| 25 | Translations of the new texts | **Spanish and French now**, before the pull requests are merged (`check-i18n` stays green). |
| 26 | The Settings > Storage door | **Accepted** as built: an "Other drives" list plus an "Open Places in Files" button; Eject lives on the cards in Places. |

## Mockups

| Screen | Phone (390 x 844) | Desktop (1180 x 820) |
|---|---|---|
| Devices overview (Places) | [01-places-phone](mockups-fm-storage-2026-12-28/01-places-phone.png) | [01-places-desktop](mockups-fm-storage-2026-12-28/01-places-desktop.png) |
| Browse and select | [02-browse-phone](mockups-fm-storage-2026-12-28/02-browse-phone.png) | [02-browse-desktop](mockups-fm-storage-2026-12-28/02-browse-desktop.png) |
| Copy and move dialog, with free space and checks | [03-copy-phone](mockups-fm-storage-2026-12-28/03-copy-phone.png) | [03-move-desktop](mockups-fm-storage-2026-12-28/03-move-desktop.png) |
| Progress (and Stop, asked in place) | [04-progress-phone](mockups-fm-storage-2026-12-28/04-progress-phone.png) | [04-progress-desktop](mockups-fm-storage-2026-12-28/04-progress-desktop.png) |
| Done, with the check | [05-done-phone](mockups-fm-storage-2026-12-28/05-done-phone.png) | [05-done-desktop](mockups-fm-storage-2026-12-28/05-done-desktop.png) |
| Errors: unplugged, during a recording, and all states | [06-unplugged-phone](mockups-fm-storage-2026-12-28/06-unplugged-phone.png), [06-recording-phone](mockups-fm-storage-2026-12-28/06-recording-phone.png) | [06-errors-desktop](mockups-fm-storage-2026-12-28/06-errors-desktop.png) (unplugged, read-only, full, mismatch, recording, FAT32, restart, no room) |
| Choosing the capture drive | [07-capture-phone](mockups-fm-storage-2026-12-28/07-capture-phone.png) | [07-capture-desktop](mockups-fm-storage-2026-12-28/07-capture-desktop.png) (a drive with `rustflare/`) |
| Eject | [08-eject-phone](mockups-fm-storage-2026-12-28/08-eject-phone.png) | [08-eject-desktop](mockups-fm-storage-2026-12-28/08-eject-desktop.png) |

The mockups use the night theme's tokens (DESIGN.md) in a stand-alone stylesheet (`fm.css`); they are pictures of the proposal, not product code. Regenerate with `python3 gen.py && node render.mjs` in that folder (Playwright from `web/`, browsers from `PLAYWRIGHT_BROWSERS_PATH`). Not drawn: the red and day themes (the build follows DESIGN.md's rules for them), and the *More* menu that takes the rest of today's toolbar.
