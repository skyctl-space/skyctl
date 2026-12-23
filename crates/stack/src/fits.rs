//! FITS output for a stacked still: unsigned 16-bit (BZERO = 32768) or 32-bit float, rows bottom-up like the recorder's FITS.

use std::path::Path;

pub(crate) fn card(key: &str, value: &str, comment: &str) -> String {
    let mut s = format!("{key:<8}= {value:>20}");
    if !comment.is_empty() {
        s.push_str(&format!(" / {comment}"));
    }
    s.truncate(80);
    format!("{s:<80}")
}

fn text(v: &str) -> String { format!("'{}'", v.replace('\'', "''")) }

/// Header entries beyond the structural ones: (key, already formatted value, comment).
pub type Extra = (String, String, String);

pub fn write(path: &Path, w: usize, h: usize, data: &[f32], float: bool, extra: &[Extra]) -> std::io::Result<()> {
    write_planes(path, w, h, &[data], float, extra)
}

/// One plane (NAXIS = 2), or the planes of a colour image (NAXIS = 3, NAXIS3 = the number of planes: red, green, blue), each stored
/// bottom-up.
pub fn write_planes(path: &Path, w: usize, h: usize, planes: &[&[f32]], float: bool, extra: &[Extra]) -> std::io::Result<()> {
    let mut cards = vec![
        card("SIMPLE", "T", "conforms to FITS"),
        card("BITPIX", if float { "-32" } else { "16" }, ""),
        card("NAXIS", if planes.len() > 1 { "3" } else { "2" }, ""),
        card("NAXIS1", &w.to_string(), ""),
        card("NAXIS2", &h.to_string(), ""),
    ];
    if planes.len() > 1 {
        cards.push(card("NAXIS3", &planes.len().to_string(), "planes: red, green, blue"));
    }
    if !float {
        cards.push(card("BZERO", "32768", "unsigned 16-bit offset"));
        cards.push(card("BSCALE", "1", ""));
    }
    cards.push(card("ROWORDER", &text("BOTTOM-UP"), "first row is the bottom of the image"));
    cards.push(card("SWCREATE", &text("skyctl-stack"), ""));
    for (k, v, c) in extra {
        cards.push(card(k, v, c));
    }
    cards.push(format!("{:<80}", "END"));
    let mut head: Vec<u8> = cards.concat().into_bytes();
    while head.len() % 2880 != 0 {
        head.push(b' ');
    }
    let mut body = Vec::with_capacity(planes.len() * w * h * if float { 4 } else { 2 });
    for data in planes {
        for y in (0..h).rev() {
            for &v in &data[y * w..(y + 1) * w] {
                if float {
                    body.extend_from_slice(&v.to_be_bytes());
                } else {
                    let u = v.round().clamp(0.0, 65535.0) as u16;
                    body.extend_from_slice(&(u ^ 0x8000).to_be_bytes());
                }
            }
        }
    }
    while body.len() % 2880 != 0 {
        body.push(0);
    }
    // beside its name as `<name>.part`, synced, renamed, folder synced: a power cut never leaves a short stack under its name
    skyctl_core::durable::write_atomic(path, &[&head, &body], skyctl_core::durable::Sync::Full)
}

pub fn quoted(v: &str) -> String { text(v) }

/// Reads a FITS still written by `write` (and similar): 16-bit (with BZERO) or 32-bit float, two axes. Rows come back top-down
/// (the file has them bottom-up when ROWORDER says so, as ours do).
pub fn read(path: &Path) -> Result<(usize, usize, Vec<f32>), String> {
    read_with_cards(path).map(|(w, h, v, _)| (w, h, v))
}

/// The value of one header card: a quoted string up to its closing quote ('' is a quote inside), otherwise up to the comment.
fn card_value(rest: &str) -> String {
    let t = rest.trim_start();
    if let Some(q) = t.strip_prefix('\'') {
        let (mut out, mut chars) = (String::new(), q.chars().peekable());
        while let Some(c) = chars.next() {
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    out.push('\'');
                    chars.next();
                    continue;
                }
                break;
            }
            out.push(c);
        }
        return out.trim_end().to_string();
    }
    t.split('/').next().unwrap_or("").trim().to_string()
}

/// Only the header cards of a FITS file (the pixels are not read).
pub fn read_cards(path: &Path) -> Result<Vec<(String, String)>, String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut head = Vec::new();
    loop {
        let mut block = [0u8; 2880];
        f.read_exact(&mut block).map_err(|_| "not a FITS file".to_string())?;
        head.extend_from_slice(&block);
        if block.chunks(80).any(|c| c.starts_with(b"END     ")) || head.len() > 2880 * 64 {
            break;
        }
    }
    Ok(cards_of(&head))
}

fn cards_of(head: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for c in head.chunks(80) {
        if c.starts_with(b"END     ") {
            break;
        }
        let line = String::from_utf8_lossy(c).to_string();
        if line.len() > 10 && line.get(8..10) == Some("= ") {
            out.push((line[..8].trim().to_string(), card_value(&line[10..])));
        }
    }
    out
}

/// Like `read`, and the header cards as (key, value) pairs: strings unquoted, comments dropped.
pub fn read_with_cards(path: &Path) -> Result<(usize, usize, Vec<f32>, Vec<(String, String)>), String> {
    let (w, h, mut planes, cards) = read_planes(path)?;
    // a colour stack read as one picture is its luminance (the measures, the grade and the previews of a mono file all work on it)
    let v = if planes.len() == 3 { crate::colour::luminance(&planes[0], &planes[1], &planes[2]) } else { planes.swap_remove(0) };
    Ok((w, h, v, cards))
}

/// Every plane of a FITS still written by `write_planes` (one, or three for a colour stack: red, green, blue), rows top-down.
pub fn read_planes(path: &Path) -> Result<(usize, usize, Vec<Vec<f32>>, Vec<(String, String)>), String> {
    let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let end = b.windows(80).step_by(80).position(|c| c.starts_with(b"END     ")).ok_or("not a FITS file")?;
    let head = String::from_utf8_lossy(&b[..(end + 1) * 80]).to_string();
    let cards = cards_of(head.as_bytes());
    let key = |k: &str| -> Option<String> {
        head.as_bytes().chunks(80).find_map(|c| {
            let line = std::str::from_utf8(c).ok()?;
            (line.starts_with(&format!("{k:<8}="))).then(|| line[10..].split('/').next().unwrap_or("").trim().trim_matches('\'').trim().to_string())
        })
    };
    let num = |k: &str| key(k).and_then(|v| v.parse::<f64>().ok());
    let (bitpix, w, h) = (num("BITPIX").ok_or("no BITPIX")? as i64, num("NAXIS1").ok_or("no NAXIS1")? as usize, num("NAXIS2").ok_or("no NAXIS2")? as usize);
    let np = if num("NAXIS").unwrap_or(2.0) as usize >= 3 { num("NAXIS3").unwrap_or(1.0) as usize } else { 1 };
    if np != 1 && np != 3 {
        return Err(format!("{np} planes: only mono and three-plane colour stacks are read"));
    }
    let bzero = num("BZERO").unwrap_or(0.0) as f32;
    let data = &b[(end * 80 / 2880 + 1) * 2880..];
    let flip = key("ROWORDER").map_or(false, |v| v.eq_ignore_ascii_case("BOTTOM-UP"));
    let n = w * h * np;
    let mut v: Vec<f32> = match bitpix {
        // 8-bit camera frames are unsigned bytes (BZERO 0)
        8 if data.len() >= n => data[..n].iter().map(|&c| f32::from(c) + bzero).collect(),
        16 if data.len() >= n * 2 => data[..n * 2].chunks_exact(2).map(|c| i16::from_be_bytes([c[0], c[1]]) as f32 + bzero).collect(),
        -32 if data.len() >= n * 4 => data[..n * 4].chunks_exact(4).map(|c| f32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect(),
        _ => return Err(format!("unsupported FITS data (BITPIX {bitpix}) or a truncated file")),
    };
    let mut planes: Vec<Vec<f32>> = Vec::with_capacity(np);
    for _ in 0..np {
        let rest = v.split_off(w * h);
        let plane = std::mem::replace(&mut v, rest);
        planes.push(if flip { plane.chunks(w).rev().flatten().copied().collect() } else { plane });
    }
    Ok((w, h, planes, cards))
}

/// An 8-bit preview no wider than `max_w`: box-averaged down, then stretched between the 1st and 99.7th percentile with a gamma of
/// 0.7. For display only. Returns (width, height, pixels top-down).
pub fn preview(path: &Path, max_w: usize) -> Result<(usize, usize, Vec<u8>), String> {
    let (w, h, v) = read(path)?;
    Ok(stretch_small(&v, w, h, max_w))
}

/// Box-averaged down to at most `max_w` wide and stretched like `preview`.
fn stretch_small(v: &[f32], w: usize, h: usize, max_w: usize) -> (usize, usize, Vec<u8>) {
    let (ow, oh, small) = box_down(v, w, h, max_w);
    let (lo, hi) = percentiles(&small);
    let span = (hi - lo).max(1e-6);
    (ow, oh, small.iter().map(|&p| (((p - lo) / span).clamp(0.0, 1.0).powf(0.7) * 255.0) as u8).collect())
}

fn percentiles(small: &[f32]) -> (f32, f32) {
    let mut sorted: Vec<f32> = small.iter().step_by(4).copied().collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let at = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
    (at(0.01), at(0.997))
}

fn box_down(v: &[f32], w: usize, h: usize, max_w: usize) -> (usize, usize, Vec<f32>) {
    let f = (w + max_w - 1) / max_w.max(1);
    let f = f.max(1);
    let (ow, oh) = (w / f, h / f);
    let mut small = vec![0f32; ow * oh];
    for y in 0..oh {
        for x in 0..ow {
            let mut s = 0.0;
            for dy in 0..f {
                for dx in 0..f {
                    s += v[(y * f + dy) * w + x * f + dx];
                }
            }
            small[y * ow + x] = s / (f * f) as f32;
        }
    }
    (ow, oh, small)
}

/// The same picture of a colour stack, as interleaved RGB bytes. For display only (the stack itself is not white balanced): the
/// three planes get the gains that make the bright part of the picture neutral (the mean of the pixels above half the 95th percentile of
/// the luminance, capped at 4x), then one stretch for all three, so the colours between the channels are kept.
pub fn preview_rgb(path: &Path, max_w: usize) -> Result<(usize, usize, Vec<u8>), String> {
    let (w, h, planes, _) = read_planes(path)?;
    if planes.len() != 3 {
        let (ow, oh, g) = stretch_small(&planes[0], w, h, max_w);
        return Ok((ow, oh, g.iter().flat_map(|&v| [v, v, v]).collect()));
    }
    let small: Vec<(usize, usize, Vec<f32>)> = planes.iter().map(|p| box_down(p, w, h, max_w)).collect();
    let (ow, oh) = (small[0].0, small[0].1);
    let lum: Vec<f32> = crate::colour::luminance(&small[0].2, &small[1].2, &small[2].2);
    let (_, hi) = percentiles(&lum);
    let thr = 0.5 * hi;
    let mut sums = [0f64; 3];
    let mut n = 0usize;
    for (i, &l) in lum.iter().enumerate() {
        if l > thr {
            for c in 0..3 {
                sums[c] += small[c].2[i] as f64;
            }
            n += 1;
        }
    }
    let gain: [f32; 3] = if n > 0 && sums[0] > 0.0 && sums[1] > 0.0 && sums[2] > 0.0 {
        [(sums[1] / sums[0]).clamp(0.25, 4.0) as f32, 1.0, (sums[1] / sums[2]).clamp(0.25, 4.0) as f32]
    } else {
        [1.0; 3]
    };
    let bal: Vec<Vec<f32>> = (0..3).map(|c| small[c].2.iter().map(|&v| v * gain[c]).collect()).collect();
    let all: Vec<f32> = crate::colour::luminance(&bal[0], &bal[1], &bal[2]);
    let (lo, hi) = percentiles(&all);
    let span = (hi - lo).max(1e-6);
    let mut out = Vec::with_capacity(ow * oh * 3);
    for i in 0..ow * oh {
        for c in 0..3 {
            out.push((((bal[c][i] - lo) / span).clamp(0.0, 1.0).powf(0.7) * 255.0) as u8);
        }
    }
    Ok((ow, oh, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back_upright_in_both_formats() {
        let dir = std::env::temp_dir().join(format!("rf-fits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (12, 8);
        let data: Vec<f32> = (0..w * h).map(|i| (i * 100) as f32).collect(); // row 0 (top) is the darkest
        for float in [true, false] {
            let p = dir.join(if float { "f.fits" } else { "u.fits" });
            write(&p, w, h, &data, float, &[("EXPTIME".into(), "0.5".into(), "".into())]).unwrap();
            let (rw, rh, back) = read(&p).unwrap();
            assert_eq!((rw, rh), (w, h));
            assert_eq!(back, data, "float = {float}");
        }
        let (pw, ph, px) = preview(&dir.join("f.fits"), 6).unwrap();
        assert_eq!((pw, ph), (6, 4));
        assert!(px[0] < px[px.len() - 1], "the top row of the picture is the first row of the data");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn three_planes_are_written_and_read_back_and_the_colour_preview_keeps_the_colours_between_them() {
        let dir = std::env::temp_dir().join(format!("rf-fits-rgb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (16, 8);
        // the left half is reddish, the right half bluish, and the overall mean is neutral
        let plane = |l: f32, r: f32| -> Vec<f32> { (0..w * h).map(|i| if i % w < w / 2 { l } else { r } * 1000.0 + (i / w) as f32).collect() };
        let planes = [plane(2.0, 0.5), plane(1.0, 1.0), plane(0.5, 2.0)];
        for float in [true, false] {
            let p = dir.join(if float { "c.fits" } else { "cu.fits" });
            write_planes(&p, w, h, &[&planes[0], &planes[1], &planes[2]], float, &[("BAYERPAT".into(), quoted("RGGB"), "".into())]).unwrap();
            let (rw, rh, back, cards) = read_planes(&p).unwrap();
            assert_eq!((rw, rh, back.len()), (w, h, 3));
            for c in 0..3 {
                assert_eq!(back[c], planes[c].iter().map(|v| if float { *v } else { v.round() }).collect::<Vec<_>>(), "plane {c}, float {float}");
            }
            assert!(cards.iter().any(|c| c.0 == "NAXIS3" && c.1 == "3") && cards.iter().any(|c| c.0 == "BAYERPAT" && c.1 == "RGGB"));
            // read as one picture it is the luminance
            let (_, _, lum, _) = read_with_cards(&p).unwrap();
            assert_eq!(lum.len(), w * h);
        }
        let (pw, ph, rgb) = preview_rgb(&dir.join("c.fits"), 16).unwrap();
        assert_eq!((pw, ph, rgb.len()), (w, h, w * h * 3));
        let (left, right) = (&rgb[(3 * pw + 2) * 3..(3 * pw + 2) * 3 + 3], &rgb[(3 * pw + 13) * 3..(3 * pw + 13) * 3 + 3]);
        assert!(left[0] > left[2] + 40 && right[2] > right[0] + 40, "left {left:?} right {right:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod save_tests {
    use super::*;

    #[test]
    fn a_stack_is_saved_whole_beside_no_part_and_reads_back() {
        let d = std::env::temp_dir().join(format!("skyctl-stackfits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("s.fits");
        let data: Vec<f32> = (0..12).map(|i| i as f32 * 1.5).collect();
        write(&p, 4, 3, &data, true, &[]).unwrap();
        assert!(!skyctl_core::durable::part_path(&p).exists());
        assert_eq!(read(&p).unwrap().2, data);
        assert_eq!(skyctl_core::durable::fits_expected_len(&p).unwrap(), Some(std::fs::metadata(&p).unwrap().len()));
        // a killed writer's leftover is not a stack: the watcher and the lister only take `.fits`
        std::fs::write(d.join("t.fits.part"), b"half").unwrap();
        assert!(skyctl_core::durable::is_part(&d.join("t.fits.part")) && d.join("t.fits.part").extension().unwrap() != "fits");
        let _ = std::fs::remove_dir_all(&d);
    }
}
