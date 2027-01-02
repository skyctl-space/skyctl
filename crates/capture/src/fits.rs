//! Minimal FITS writer: one primary HDU per frame, 8-bit unsigned or 16-bit (BZERO = 32768) data.
//! FITS stores the bottom row first, so rows are written bottom-to-top to match what PNG and the live view show.

use skyctl_core::{Error, Frame, PixelFormat, Result};
use skyctl_core::durable::Sync;
use std::path::Path;
use std::time::SystemTime;

/// Optional header values describing how the frame was taken.
#[derive(Clone, Debug, Default)]
pub struct FitsMeta {
    pub instrument: Option<String>,
    pub exposure_us: Option<f64>,
    pub gain: Option<f64>,
    pub object: Option<String>,
    /// The filter in the light path (from the filter wheel): `FILTER`.
    pub filter: Option<String>,
    /// The rotator's own (mechanical) angle in degrees when the frame (or burst) started: `ROTATANG`. `None` without a rotator, or while it turns.
    pub rotator_angle_deg: Option<f64>,
    /// The sky position angle of the picture in degrees (the angle plus the offset the owner synced): `OBJCTROT`, the card MaxIm DL, SGP and
    /// NINA write for the field rotation.
    pub rotator_pa_deg: Option<f64>,
    /// Sensor temperature in degrees Celsius when the frame (or burst) started: `CCD-TEMP`. Dark frames only match light frames taken at the same temperature.
    pub sensor_temp_c: Option<f64>,
    /// The cooler's target in degrees Celsius, only while the cooler is on: `SET-TEMP`.
    pub set_temp_c: Option<f64>,
    /// `IMAGETYP`: what kind of frame this is, as stacking tools sort them ("Light Frame").
    pub image_type: Option<String>,
    /// The camera's offset (black level) setting: `OFFSET`.
    pub offset: Option<f64>,
    /// `XBINNING` and `YBINNING`.
    pub binning: Option<u32>,
    /// The sensor's own pixel size in micrometres; `XPIXSZ` and `YPIXSZ` are this times the binning.
    pub pixel_size_um: Option<f64>,
    /// Effective focal length (with the Barlow or reducer) in millimetres: `FOCALLEN`.
    pub focal_length_mm: Option<f64>,
    /// Where the mount points when the frame (or burst) started, from the mount's own reading (RA in hours, Dec in degrees, in the mount's epoch):
    /// `RA`, `DEC` (degrees), `OBJCTRA`, `OBJCTDEC` (sexagesimal). The site's coordinates are never written.
    pub pointing: Option<(f64, f64)>,
    /// The focuser's position in steps: `FOCUSPOS`.
    pub focus_pos: Option<f64>,
    /// The focuser's temperature sensor in degrees Celsius: `FOCUSTEM`.
    pub focus_temp_c: Option<f64>,
    /// More cards by name (a mosaic panel's `MOSAIC`, `PANEL`, ...): `PANELRA` and `PANELDEC` are numbers, the rest text.
    pub cards: Vec<(String, String)>,
    /// Extra free-text history cards (e.g. "flat applied: no").
    pub comments: Vec<String>,
    /// Where the picture points, from a plate solve of this very picture: the standard WCS cards (a tangent projection on the J2000 sky).
    pub wcs: Option<FitsWcs>,
    /// Tags of what was off while the frame was taken, written as `SKYFLAGS` (a comma list). Fixed for the file.
    pub tags: Vec<String>,
    /// Where the tags come from when the frame is written: a night run raises them (`FrameTags`); read at each encode, which uses up the once tags.
    /// When set it replaces `tags`.
    pub tag_source: Option<std::sync::Arc<crate::tags::FrameTags>>,
}

/// A plate solution in FITS terms: the reference point on the sky (degrees, J2000), its pixel in this file (FITS numbering, the first pixel is 1), and
/// the matrix `CD` (degrees per pixel) that turns pixel offsets into sky offsets: `[CD1_1, CD1_2, CD2_1, CD2_2]`.
#[derive(Clone, Debug)]
pub struct FitsWcs {
    pub crval: (f64, f64),
    pub crpix: (f64, f64),
    pub cd: [f64; 4],
}

fn card(key: &str, value: &str, comment: &str) -> String {
    // numbers and logicals are right-justified to column 30; strings start at column 11
    let mut c = if value.starts_with('\'') { format!("{key:<8}= {value:<20}") } else { format!("{key:<8}= {value:>20}") };
    if !comment.is_empty() {
        c.push_str(" / ");
        c.push_str(comment);
    }
    c.truncate(80);
    format!("{c:<80}")
}

fn text_card(key: &str, text: &str) -> String {
    let t: String = text.chars().filter(|c| c.is_ascii() && *c != '\'').take(60).collect();
    card(key, &format!("'{t:<8}'"), "")
}

/// The keyword of the frame tags: a comma list, `SKYFLAGS= 'focus_suspect,tracking_gap'`. A list too long for one card continues on `CONTINUE` cards
/// (the long-string convention: the text ends with `&`). Only the tag names (ASCII letters, digits, `_`, `,`) are ever written.
pub const FLAGS_KEY: &str = "SKYFLAGS";

fn flags_cards(list: &str) -> Vec<String> {
    let clean: String = list.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ',').collect();
    // 80 - 10 (the key and "= ") - 2 quotes, and one more for the `&` of a continued card
    const ROOM: usize = 67;
    let mut cards = Vec::new();
    let mut rest = clean.as_str();
    let mut first = true;
    while !rest.is_empty() || first {
        let last = rest.len() <= ROOM + 1;
        let take = if last { rest.len() } else { ROOM };
        let (chunk, tail) = rest.split_at(take);
        let value = if last { format!("'{chunk}'") } else { format!("'{chunk}&'") };
        cards.push(if first { format!("{:<80}", format!("{FLAGS_KEY}= {value}")) } else { format!("{:<80}", format!("CONTINUE  {value}")) });
        first = false;
        rest = tail;
    }
    cards
}

/// The tags in a FITS header's cards, read back (`SKYFLAGS` and its `CONTINUE` cards). Empty when the frame has none.
pub fn flags_of(header_cards: &[String]) -> Vec<String> {
    let text = |line: &str, from: usize| -> String {
        let v = line.get(from..).unwrap_or("").trim();
        v.strip_prefix('\'').and_then(|q| q.split('\'').next()).unwrap_or("").trim_end().to_string()
    };
    let mut out = String::new();
    let mut inside = false;
    for c in header_cards {
        if c.starts_with(FLAGS_KEY) && c.get(8..10) == Some("= ") {
            out = text(c, 10);
            inside = out.ends_with('&');
        } else if inside && c.starts_with("CONTINUE") {
            out.pop();
            out.push_str(&text(c, 10));
            inside = out.ends_with('&');
        } else {
            inside = false;
        }
    }
    out.split(',').filter(|t| !t.is_empty()).map(str::to_string).collect()
}

/// The tags of a FITS file on disk, read from its header only. Empty for a file that is not FITS, cannot be read, or has none.
pub fn read_flags(path: &Path) -> Vec<String> {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else { return vec![] };
    let mut cards = Vec::new();
    for _ in 0..8 {
        let mut block = [0u8; 2880];
        if f.read_exact(&mut block).is_err() { return vec![] }
        let mut ended = false;
        for c in block.chunks(80) {
            if c.starts_with(b"END     ") { ended = true; break; }
            cards.push(String::from_utf8_lossy(c).to_string());
        }
        if ended { break; }
    }
    flags_of(&cards)
}

/// `HH MM SS.ss` (hours) or `+DD MM SS.s` (degrees, with a sign), the form `OBJCTRA` and `OBJCTDEC` take.
fn sexagesimal(v: f64, signed: bool) -> String {
    let neg = v < 0.0;
    let a = v.abs();
    let d = a.floor();
    let m = ((a - d) * 60.0).floor();
    let sec = ((a - d) * 60.0 - m) * 60.0;
    let (mut d, mut m, mut sec) = (d as i32, m as i32, if signed { (sec * 10.0).round() / 10.0 } else { (sec * 100.0).round() / 100.0 });
    if sec >= 60.0 { sec -= 60.0; m += 1; }
    if m >= 60 { m -= 60; d += 1; }
    if signed { format!("{}{d:02} {m:02} {sec:04.1}", if neg { '-' } else { '+' }) } else { format!("{d:02} {m:02} {sec:05.2}") }
}

/// ISO 8601 UTC timestamp (to milliseconds) for a `SystemTime`, without any date library.
pub fn iso8601(t: SystemTime) -> String {
    let d = t.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}", rem / 3600, rem % 3600 / 60, rem % 60, d.subsec_millis())
}

/// Builds the whole file in memory (header padded to 2880 bytes, data padded likewise).
pub fn encode(frame: &Frame, meta: &FitsMeta) -> Vec<u8> {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let sixteen = frame.format == PixelFormat::Mono16;
    let mut cards = vec![
        card("SIMPLE", "T", "conforms to FITS standard"),
        card("BITPIX", if sixteen { "16" } else { "8" }, ""),
        card("NAXIS", "2", ""),
        card("NAXIS1", &w.to_string(), "width"),
        card("NAXIS2", &h.to_string(), "height"),
    ];
    if sixteen {
        cards.push(card("BZERO", "32768", "unsigned 16-bit offset"));
        cards.push(card("BSCALE", "1", ""));
    }
    cards.push(card("DATE-OBS", &format!("'{}'", iso8601(frame.captured_at)), "UTC, start of the exposure"));
    if let Some(b) = frame.bayer {
        cards.push(text_card("BAYERPAT", b.name()));
        cards.push(card("XBAYROFF", "0", ""));
        cards.push(card("YBAYROFF", "0", ""));
    }
    cards.push(text_card("SWCREATE", "SkyCtl"));
    if let Some(i) = &meta.instrument {
        cards.push(text_card("INSTRUME", i));
    }
    if let Some(t) = &meta.image_type {
        cards.push(text_card("IMAGETYP", t));
    }
    if let Some(o) = &meta.object {
        cards.push(text_card("OBJECT", o));
    }
    for (k, v) in &meta.cards {
        cards.push(match v.parse::<f64>() {
            Ok(_) if k == "PANELRA" || k == "PANELDEC" => card(k, v, "planned panel centre, degrees (J2000)"),
            _ => text_card(k, v),
        });
    }
    if let Some(f) = &meta.filter {
        cards.push(text_card("FILTER", f));
    }
    if let Some(a) = meta.rotator_angle_deg {
        cards.push(card("ROTATANG", &format!("{a:.2}"), "rotator mechanical angle, degrees"));
    }
    if let Some(p) = meta.rotator_pa_deg {
        cards.push(card("OBJCTROT", &format!("{p:.2}"), "sky position angle, degrees"));
    }
    if let Some(e) = meta.exposure_us {
        cards.push(card("EXPTIME", &format!("{:.6}", e / 1e6), "exposure, seconds"));
    }
    if let Some(g) = meta.gain {
        cards.push(card("GAIN", &format!("{g}"), "camera gain setting"));
    }
    if let Some(o) = meta.offset {
        cards.push(card("OFFSET", &format!("{o}"), "camera offset setting"));
    }
    if let Some(b) = meta.binning {
        cards.push(card("XBINNING", &b.to_string(), ""));
        cards.push(card("YBINNING", &b.to_string(), ""));
        if let Some(p) = meta.pixel_size_um {
            let v = format!("{:.3}", p * b as f64);
            cards.push(card("XPIXSZ", &v, "pixel size with binning, micrometres"));
            cards.push(card("YPIXSZ", &v, "pixel size with binning, micrometres"));
        }
    }
    if let Some(f) = meta.focal_length_mm {
        cards.push(card("FOCALLEN", &format!("{f:.1}"), "effective focal length, mm"));
    }
    if let Some((ra_h, dec)) = meta.pointing {
        cards.push(card("RA", &format!("{:.6}", ra_h * 15.0), "mount RA, degrees"));
        cards.push(card("DEC", &format!("{dec:.6}"), "mount Dec, degrees"));
        cards.push(text_card("OBJCTRA", &sexagesimal(ra_h, false)));
        cards.push(text_card("OBJCTDEC", &sexagesimal(dec, true)));
    }
    if let Some(p) = meta.focus_pos {
        cards.push(card("FOCUSPOS", &format!("{p:.0}"), "focuser position, steps"));
    }
    if let Some(t) = meta.focus_temp_c {
        cards.push(card("FOCUSTEM", &format!("{t:.1}"), "focuser temperature, Celsius"));
    }
    if let Some(t) = meta.sensor_temp_c {
        cards.push(card("CCD-TEMP", &format!("{t:.1}"), "sensor temperature, Celsius"));
    }
    if let Some(t) = meta.set_temp_c {
        cards.push(card("SET-TEMP", &format!("{t:.1}"), "cooler target, Celsius"));
    }
    if let Some(w) = &meta.wcs {
        cards.push(card("WCSAXES", "2", "plate solved"));
        cards.push(text_card("CTYPE1", "RA---TAN"));
        cards.push(text_card("CTYPE2", "DEC--TAN"));
        cards.push(card("CRVAL1", &format!("{:.8}", w.crval.0), "RA of the reference pixel, degrees (J2000)"));
        cards.push(card("CRVAL2", &format!("{:.8}", w.crval.1), "Dec of the reference pixel, degrees (J2000)"));
        cards.push(card("CRPIX1", &format!("{:.3}", w.crpix.0), "reference pixel, x"));
        cards.push(card("CRPIX2", &format!("{:.3}", w.crpix.1), "reference pixel, y"));
        for (k, v) in ["CD1_1", "CD1_2", "CD2_1", "CD2_2"].iter().zip(w.cd) {
            cards.push(card(k, &format!("{v:.10e}"), "degrees per pixel"));
        }
        cards.push(card("EQUINOX", "2000.0", ""));
        cards.push(text_card("RADESYS", "FK5"));
    }
    let tags = match &meta.tag_source { Some(src) => src.for_next_frame(), None => meta.tags.clone() };
    if !tags.is_empty() {
        cards.extend(flags_cards(&tags.join(",")));
    }
    for c in &meta.comments {
        let t: String = c.chars().filter(|c| c.is_ascii()).take(72).collect();
        cards.push(format!("{:<80}", format!("COMMENT {t}")));
    }
    cards.push(format!("{:<80}", "END"));
    let mut out: Vec<u8> = cards.concat().into_bytes();
    while out.len() % 2880 != 0 {
        out.push(b' ');
    }
    let bpp = frame.format.bytes_per_pixel();
    // one allocation for the whole file: a frame of 61 MP is 123 MB, and doubling a vector that big would peak at twice that (audit of 2026-12-14, ADR 0055)
    out.reserve(w * h * bpp + 2880);
    for y in (0..h).rev() {
        let row = &frame.data[y * w * bpp..(y + 1) * w * bpp];
        if sixteen {
            for px in row.chunks_exact(2) {
                let v = u16::from_le_bytes([px[0], px[1]]) as i32 - 32768;
                out.extend_from_slice(&(v as i16).to_be_bytes());
            }
        } else {
            out.extend_from_slice(row);
        }
    }
    while out.len() % 2880 != 0 {
        out.push(0);
    }
    out
}

/// Saves a FITS frame crash safely: written to `<name>.part`, synced, renamed to `path` and the folder synced, so a power cut leaves either no
/// file of that name or the whole one (`skyctl_core::durable`). For a frame that must count (a single, a sequence frame).
pub fn write_fits(path: &Path, frame: &Frame, meta: &FitsMeta) -> Result<()> {
    write_fits_with(path, frame, meta, Sync::Full)
}

/// `write_fits` with the folder sync left out (`Sync::File`): for the frames of a burst, whose caller syncs the folder once at the end. The
/// file itself is still synced before its rename, so the final name is never a short file.
pub fn write_fits_with(path: &Path, frame: &Frame, meta: &FitsMeta, sync: Sync) -> Result<()> {
    let bytes = encode(frame, meta);
    skyctl_core::durable::write_atomic(path, &[&bytes], sync).map_err(Error::Io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_data_follow_the_standard() {
        // 2x2, bottom row (y=1) must come first; 16-bit values offset by 32768, big endian
        let f = Frame::new(2, 2, PixelFormat::Mono16, [1u16, 2, 65535, 32768].iter().flat_map(|v| v.to_le_bytes()).collect());
        let b = encode(&f, &FitsMeta { instrument: Some("Cam".into()), exposure_us: Some(2500.0), gain: Some(71.0), ..Default::default() });
        assert_eq!(b.len() % 2880, 0);
        let head = std::str::from_utf8(&b[..2880]).unwrap();
        assert!(head.starts_with("SIMPLE  =                    T"));
        assert!(head.contains("BITPIX  =                   16") && head.contains("BZERO   =                32768"));
        assert!(head.contains("NAXIS1  =                    2") && head.contains("EXPTIME ="));
        assert!(head.contains("INSTRUME= 'Cam     '") && head.contains("END"));
        for i in 0..head.len() / 80 {
            assert_eq!(head[i * 80..(i + 1) * 80].len(), 80);
        }
        let d = &b[2880..2880 + 8];
        let vals: Vec<i16> = d.chunks(2).map(|c| i16::from_be_bytes([c[0], c[1]])).collect();
        // bottom row first: [65535, 32768] then [1, 2], each minus 32768
        assert_eq!(vals, vec![32767, 0, -32767, -32766]);
    }

    #[test]
    fn the_cards_stacking_tools_read() {
        let f = Frame::new(2, 2, PixelFormat::Mono16, vec![0; 8]);
        let head = |m: FitsMeta| String::from_utf8_lossy(&encode(&f, &m)[..2880]).to_string();
        let h = head(FitsMeta { image_type: Some("Light Frame".into()), offset: Some(30.0), binning: Some(2), pixel_size_um: Some(3.76), focal_length_mm: Some(480.0), ..Default::default() });
        for c in ["IMAGETYP= 'Light Frame'", "OFFSET  =                   30", "XBINNING=                    2", "YBINNING=                    2", "XPIXSZ  =                7.520", "YPIXSZ  =                7.520", "FOCALLEN=                480.0"] {
            assert!(h.contains(c), "{c} missing in {h}");
        }
        let none = head(FitsMeta::default());
        for k in ["IMAGETYP", "OFFSET", "XBINNING", "XPIXSZ", "FOCALLEN"] {
            assert!(!none.contains(k), "{k} claimed without a value");
        }
    }

    #[test]
    fn the_frame_tags_are_one_card_a_comma_list_read_back_and_nothing_without_tags() {
        let f = Frame::new(2, 2, PixelFormat::Mono16, vec![0; 8]);
        let head = |m: &FitsMeta| String::from_utf8_lossy(&encode(&f, m)[..2880]).to_string();
        let cards = |h: &str| h.as_bytes().chunks(80).map(|c| String::from_utf8_lossy(c).to_string()).collect::<Vec<_>>();
        assert!(!head(&FitsMeta::default()).contains("SKYFLAGS"), "no tag, no card");
        let h = head(&FitsMeta { tags: vec!["focus_suspect".into(), "tracking_gap".into()], ..Default::default() });
        assert!(h.contains("SKYFLAGS= 'focus_suspect,tracking_gap'"), "{h}");
        assert_eq!(flags_of(&cards(&h)), vec!["focus_suspect", "tracking_gap"]);
        // a list too long for one card continues on CONTINUE cards and reads back whole
        let all: Vec<String> = ["cooler_off_target", "focus_suspect", "guide_snr_low", "mount_unknown", "pointing_unverified", "tracking_gap", "unguided"].iter().map(|s| s.to_string()).collect();
        let h = head(&FitsMeta { tags: all.clone(), ..Default::default() });
        assert!(h.contains("CONTINUE  '"), "{h}");
        assert!(h.as_bytes().chunks(80).all(|c| c.len() == 80));
        assert_eq!(flags_of(&cards(&h)), all);
    }

    #[test]
    fn a_tag_source_is_read_for_each_frame_written_and_a_once_tag_goes_to_one() {
        let f = Frame::new(2, 2, PixelFormat::Mono16, vec![0; 8]);
        let src = std::sync::Arc::new(crate::tags::FrameTags::default());
        src.set_level("focus_suspect", true);
        let meta = FitsMeta { tag_source: Some(src.clone()), ..Default::default() };
        let dir = std::env::temp_dir().join(format!("skyctl-fits-tags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        src.raise_once("tracking_gap");
        write_fits(&dir.join("a.fits"), &f, &meta).unwrap();
        write_fits(&dir.join("b.fits"), &f, &meta).unwrap();
        src.set_level("focus_suspect", false);
        write_fits(&dir.join("c.fits"), &f, &meta).unwrap();
        assert_eq!(read_flags(&dir.join("a.fits")), vec!["focus_suspect", "tracking_gap"]);
        assert_eq!(read_flags(&dir.join("b.fits")), vec!["focus_suspect"]);
        assert!(read_flags(&dir.join("c.fits")).is_empty());
        assert!(read_flags(&dir.join("missing.fits")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn iso_time_is_right() {
        let t = SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(1_795_296_038_123);
        assert_eq!(iso8601(t), "2026-11-21T21:20:38.123");
        assert_eq!(iso8601(SystemTime::UNIX_EPOCH), "1970-01-01T00:00:00.000");
    }

    #[test]
    fn eight_bit_is_unsigned_bitpix_8() {
        let f = Frame::new(2, 1, PixelFormat::Mono8, vec![7, 9]);
        let b = encode(&f, &FitsMeta::default());
        assert!(std::str::from_utf8(&b[..2880]).unwrap().contains("BITPIX  =                    8"));
        assert_eq!(&b[2880..2882], &[7, 9]);
    }

    #[test]
    fn the_rotator_angles_are_in_the_header_only_when_known() {
        let f = Frame::new(2, 2, PixelFormat::Mono8, vec![1, 2, 3, 4]);
        let b = encode(&f, &FitsMeta { rotator_angle_deg: Some(123.456), rotator_pa_deg: Some(10.0), ..Default::default() });
        let head = std::str::from_utf8(&b[..2880]).unwrap();
        assert!(head.contains("ROTATANG=") && head.contains("123.46 / rotator mechanical angle, degrees"), "{head}");
        assert!(head.contains("OBJCTROT=") && head.contains("10.00 / sky position angle, degrees"), "{head}");
        let none = encode(&f, &FitsMeta::default());
        let head = std::str::from_utf8(&none[..2880]).unwrap();
        assert!(!head.contains("ROTATANG") && !head.contains("OBJCTROT"));
    }

    #[test]
    fn bayer_pattern_is_in_the_header() {
        let mut f = Frame::new(2, 2, PixelFormat::Mono16, vec![0; 8]);
        f.bayer = Some(skyctl_core::BayerPattern::Rggb);
        let b = encode(&f, &FitsMeta::default());
        assert!(std::str::from_utf8(&b[..2880]).unwrap().contains("BAYERPAT= 'RGGB"));
    }

    #[test]
    fn the_sensor_temperature_and_the_cooler_target_are_in_the_header_only_when_known() {
        let f = Frame::new(2, 2, PixelFormat::Mono8, vec![1, 2, 3, 4]);
        let cold = encode(&f, &FitsMeta { sensor_temp_c: Some(-9.84), set_temp_c: Some(-10.0), ..Default::default() });
        let head = std::str::from_utf8(&cold[..2880]).unwrap();
        assert!(head.contains("-9.8 / sensor temperature, Celsius"), "{head}");
        assert!(head.contains("-10.0 / cooler target, Celsius"), "{head}");
        let warm = encode(&f, &FitsMeta { sensor_temp_c: Some(25.3), ..Default::default() });
        let with_filter = String::from_utf8_lossy(&encode(&f, &FitsMeta { filter: Some("Ha".into()), ..Default::default() })[..2880]).to_string();
        assert!(with_filter.contains("FILTER  = 'Ha      '"), "{with_filter}");
        let head = std::str::from_utf8(&warm[..2880]).unwrap();
        assert!(head.contains("25.3 / sensor temperature, Celsius") && !head.contains("SET-TEMP"));
        let none = encode(&f, &FitsMeta::default());
        let head = std::str::from_utf8(&none[..2880]).unwrap();
        assert!(!head.contains("CCD-TEMP") && !head.contains("SET-TEMP"));
    }

    #[test]
    fn a_plate_solution_becomes_wcs_cards() {
        let f = Frame::new(4, 2, PixelFormat::Mono8, vec![0; 8]);
        let none = String::from_utf8_lossy(&encode(&f, &FitsMeta::default())).to_string();
        assert!(!none.contains("CTYPE1"));
        let meta = FitsMeta { wcs: Some(FitsWcs { crval: (190.0, 10.0), crpix: (2.5, 1.5), cd: [-1.0e-4, 0.0, 0.0, 1.0e-4] }), ..Default::default() };
        let h = String::from_utf8_lossy(&encode(&f, &meta)).to_string();
        for k in ["WCSAXES", "CTYPE1  = 'RA---TAN'", "CTYPE2  = 'DEC--TAN'", "CRVAL1", "CRPIX2", "CD1_1", "CD2_2", "EQUINOX", "RADESYS"] { assert!(h.contains(k), "{k}"); }
        assert!(h.contains("190.00000000") && h.contains("-1.0000000000e-4"));
    }
}

#[cfg(test)]
mod pointing_tests {
    use super::*;
    use skyctl_core::durable::Sync;

    #[test]
    fn right_ascension_and_declination_in_the_form_stacking_tools_read() {
        assert_eq!(sexagesimal(0.7123, false), "00 42 44.28");
        assert_eq!(sexagesimal(41.2687, true), "+41 16 07.3");
        assert_eq!(sexagesimal(-5.5, true), "-05 30 00.0");
        assert_eq!(sexagesimal(23.99999999, false), "24 00 00.00");
    }

    #[test]
    fn a_saved_frame_is_byte_for_byte_what_encode_makes_and_leaves_no_part() {
        let d = std::env::temp_dir().join(format!("skyctl-fits-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = Frame::new(3, 2, PixelFormat::Mono16, (0..6u16).flat_map(|v| (v * 999).to_le_bytes()).collect());
        let meta = FitsMeta { exposure_us: Some(1e6), ..Default::default() };
        for (i, sync) in [Sync::Full, Sync::File].into_iter().enumerate() {
            let p = d.join(format!("f{i}.fits"));
            write_fits_with(&p, &f, &meta, sync).unwrap();
            assert_eq!(std::fs::read(&p).unwrap(), encode(&f, &meta));
            assert!(!skyctl_core::durable::part_path(&p).exists());
        }
        // an unwritable place is an error, and no part is left
        assert!(write_fits(&d.join("no/such/dir/x.fits"), &f, &meta).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
