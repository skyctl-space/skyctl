use serde::Serialize;
use std::time::{Duration, Instant, SystemTime};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub enum PixelFormat {
    Mono8,
    /// 16 bits per pixel, little-endian in `Frame::data`.
    Mono16,
}

impl PixelFormat {
    pub fn bytes_per_pixel(self) -> usize {
        match self { PixelFormat::Mono8 => 1, PixelFormat::Mono16 => 2 }
    }
    pub fn full_scale(self) -> f64 {
        match self { PixelFormat::Mono8 => 255.0, PixelFormat::Mono16 => 65535.0 }
    }
}

/// Colour filter array layout of a one-shot-colour sensor, as seen from the top-left of the frame.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub enum BayerPattern {
    Rggb,
    Bggr,
    Grbg,
    Gbrg,
}

impl BayerPattern {
    /// Channel (0 = R, 1 = G, 2 = B) at the four positions of a 2x2 block: (0,0), (1,0), (0,1), (1,1).
    pub fn block(self) -> [usize; 4] {
        match self {
            BayerPattern::Rggb => [0, 1, 1, 2],
            BayerPattern::Bggr => [2, 1, 1, 0],
            BayerPattern::Grbg => [1, 0, 2, 1],
            BayerPattern::Gbrg => [1, 2, 0, 1],
        }
    }
    /// COLORID of the SER file format.
    pub fn ser_color_id(self) -> u32 {
        match self { BayerPattern::Rggb => 8, BayerPattern::Grbg => 9, BayerPattern::Gbrg => 10, BayerPattern::Bggr => 11 }
    }
    pub fn name(self) -> &'static str {
        match self { BayerPattern::Rggb => "RGGB", BayerPattern::Bggr => "BGGR", BayerPattern::Grbg => "GRBG", BayerPattern::Gbrg => "GBRG" }
    }
    /// The pattern of a mosaic turned 180 degrees (a meridian flip, issue #81): what was at the bottom-right is at the
    /// top-left, so it is the old pattern shifted by the last column and row. For the usual even sizes RGGB becomes BGGR
    /// and GRBG becomes GBRG; an odd width or height leaves that axis unswapped.
    pub fn rotated180(self, width: u32, height: u32) -> BayerPattern {
        if width == 0 || height == 0 { return self; }
        self.shifted(width - 1, height - 1)
    }
    /// The pattern after dropping `dx` columns and `dy` rows from the left/top (an odd crop swaps the layout).
    pub fn shifted(self, dx: u32, dy: u32) -> BayerPattern {
        let b = self.block();
        let at = |x: u32, y: u32| b[((y & 1) * 2 + (x & 1)) as usize];
        match [at(dx, dy), at(dx + 1, dy), at(dx, dy + 1), at(dx + 1, dy + 1)] {
            [0, 1, 1, 2] => BayerPattern::Rggb,
            [2, 1, 1, 0] => BayerPattern::Bggr,
            [1, 0, 2, 1] => BayerPattern::Grbg,
            _ => BayerPattern::Gbrg,
        }
    }
}

/// A single monochrome image. Colour/Bayer sensors are out of scope for now:
/// solar imaging is overwhelmingly done with mono cameras.
#[derive(Clone, Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub data: Vec<u8>,
    /// The wall-clock time (UTC) this frame's exposure STARTED, as well as it is known: what `DATE-OBS` and the SER time stamps carry. A driver
    /// that builds a frame sets it to the moment the SDK handed the frame over (`Frame::new`, the END of exposure, readout and transfer); the
    /// camera layer (`skyctl_camera`, `StartStamped`) then moves it back by the exposure. Two things can change a frame's meaning after that: a
    /// rewritten exposure in the middle of a stream, and the readout and transfer time, which no SDK reports (see "What time a file carries" in docs/guide/record.md).
    pub captured_at: SystemTime,
    /// Set for raw frames of a one-shot-colour sensor: `data` is then the undemosaiced mosaic.
    pub bayer: Option<BayerPattern>,
    /// The camera's own number of this frame (1, 2, 3 ... from when it was opened); 0 = not numbered. Stamped by the simulated camera only,
    /// for the engine's test-only frame ledger; nothing in the product reads it.
    pub seq: u64,
    /// The exposure and gain in force when this frame was taken (the simulated camera only, see `seq`).
    pub meta: Option<FrameMeta>,
    /// Which camera of the setup took this frame. One value today (`Main`); the guide camera is `Guide` (ADR 0083); a finder would add one.
    pub source: SourceId,
    /// When the frame was made, on the monotonic clock (`captured_at` is the wall clock and may be set by NTP in the middle of a night).
    /// Set by `Frame::new`; decisions that compare frame times use this one.
    pub t_mono: Instant,
}

/// The camera a frame came from.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum SourceId {
    #[default]
    Main,
    /// The guide camera (ADR 0083). Its frames take one path only (the guide picture); they never reach the tracker, the Sun model, the recorder or the live view.
    Guide,
}

/// The settings a frame was exposed with, as the camera that took it knew them.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct FrameMeta {
    pub exposure_us: f64,
    pub gain: f64,
}

/// What the live view and the exposure helpers need from every frame: see `Frame::stats`.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameStats {
    pub mean: f64,
    pub saturated: f64,
    pub histogram: Vec<f32>,
    /// The 99.99th percentile of the sampled pixels as a fraction of full scale (0..1): how bright the brightest part is. The mean and
    /// the saturated fraction say nothing about a planet, which is a tenth of a percent of the frame.
    pub peak: f64,
    /// One-shot-colour frames only: normalised R, G and B histograms from the raw mosaic (see `Frame::channel_stats`).
    pub channels: Option<ChannelStats>,
}

/// Per-channel statistics of a Bayer mosaic: each photosite counts in its own channel (0 = R, 1 = G, 2 = B).
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelStats {
    pub histogram: [Vec<f32>; 3],
    /// Fraction of each channel's sampled photosites at full scale.
    pub saturated: [f64; 3],
}

/// Resolution of the peak statistic's histogram.
const PEAK_BINS: usize = 1024;

impl Frame {
    pub fn new(width: u32, height: u32, format: PixelFormat, data: Vec<u8>) -> Frame {
        assert_eq!(data.len(), width as usize * height as usize * format.bytes_per_pixel());
        Frame { width, height, format, data, captured_at: SystemTime::now(), bayer: None, seq: 0, meta: None, source: SourceId::Main, t_mono: Instant::now() }
    }

    /// Moves `captured_at` from the moment the frame arrived back to the start of its exposure: `exposure_us` earlier, and `delay_us` more for a
    /// readout and transfer time the driver knows (none does today, so callers pass 0). Called once, by the camera layer. Never goes before 1970.
    pub fn arrival_to_exposure_start(&mut self, exposure_us: f64, delay_us: f64) {
        let back = (exposure_us.max(0.0) + delay_us.max(0.0)).min(1e15);
        let d = Duration::from_secs_f64(back / 1e6);
        self.captured_at = match self.captured_at.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(since) if since > d => self.captured_at - d,
            _ => SystemTime::UNIX_EPOCH,
        };
    }

    #[inline]
    pub fn pixel(&self, x: u32, y: u32) -> u16 {
        let i = y as usize * self.width as usize + x as usize;
        match self.format {
            PixelFormat::Mono8 => self.data[i] as u16,
            PixelFormat::Mono16 => u16::from_le_bytes([self.data[2 * i], self.data[2 * i + 1]]),
        }
    }

    /// Mean, saturated fraction and a normalised histogram in ONE pass over every 4th pixel of every 4th row (the three separate
    /// functions below read the same pixels three times). Same numbers as them.
    pub fn stats(&self, bins: usize) -> FrameStats {
        let bins = bins.max(1);
        let (w, h) = (self.width as usize, self.height as usize);
        let full = self.format.full_scale();
        let max = full as u16;
        let scale = bins as f64 / (full + 1.0);
        let mut hist = vec![0u32; bins];
        let mut fine = vec![0u32; PEAK_BINS];
        let fine_scale = PEAK_BINS as f64 / (full + 1.0);
        let (mut sum, mut sat, mut n) = (0u64, 0u64, 0u64);
        let mut tally = |v: u16| {
            fine[((v as f64 * fine_scale) as usize).min(PEAK_BINS - 1)] += 1;
            sum += v as u64;
            sat += (v >= max) as u64;
            hist[((v as f64 * scale) as usize).min(bins - 1)] += 1;
            n += 1;
        };
        match self.format {
            PixelFormat::Mono8 => {
                for y in (0..h).step_by(4) {
                    for &b in self.data[y * w..(y + 1) * w].iter().step_by(4) {
                        tally(b as u16);
                    }
                }
            }
            PixelFormat::Mono16 => {
                for y in (0..h).step_by(4) {
                    for c in self.data[2 * y * w..2 * (y + 1) * w].chunks_exact(2).step_by(4) {
                        tally(u16::from_le_bytes([c[0], c[1]]));
                    }
                }
            }
        }
        let nn = n.max(1) as f64;
        // the upper edge of the bin that holds the 99.99th percentile (the brightest 0.01 % of the samples lie above it)
        let target = (n as f64 * 0.9999).ceil() as u64;
        let (mut acc, mut peak_bin) = (0u64, PEAK_BINS - 1);
        for (i, c) in fine.iter().enumerate() {
            acc += *c as u64;
            if acc >= target { peak_bin = i; break; }
        }
        let peak = if n == 0 { 0.0 } else { ((peak_bin + 1) as f64 / PEAK_BINS as f64).min(1.0) };
        FrameStats { peak, mean: if n == 0 { 0.0 } else { sum as f64 / nn / full }, saturated: if n == 0 { 0.0 } else { sat as f64 / nn }, histogram: hist.into_iter().map(|c| c as f32 / nn as f32).collect(), channels: self.channel_stats(bins) }
    }

    /// R, G and B histograms of a Bayer frame, None for mono. Samples the 2x2 blocks at every 8th column and row (the same 1/16 of
    /// the pixels as `stats`, but all four photosites of a block, so every channel is seen: a stride of 4 would only ever land on
    /// one photosite). Green has two sites per block and is normalised by its own count.
    pub fn channel_stats(&self, bins: usize) -> Option<ChannelStats> {
        let pat = self.bayer?;
        let bins = bins.max(1);
        let (w, h) = (self.width as usize, self.height as usize);
        let full = self.format.full_scale();
        let max = full as u16;
        let scale = bins as f64 / (full + 1.0);
        let block = pat.block();
        let mut hist = [vec![0u32; bins], vec![0u32; bins], vec![0u32; bins]];
        let (mut sat, mut n) = ([0u64; 3], [0u64; 3]);
        for by in (0..h.saturating_sub(1)).step_by(8) {
            for bx in (0..w.saturating_sub(1)).step_by(8) {
                for k in 0..4 {
                    let (x, y) = (bx + (k & 1), by + (k >> 1));
                    let v = self.pixel(x as u32, y as u32);
                    let c = block[k];
                    hist[c][((v as f64 * scale) as usize).min(bins - 1)] += 1;
                    sat[c] += (v >= max) as u64;
                    n[c] += 1;
                }
            }
        }
        let norm = |c: usize| hist[c].iter().map(|&v| v as f32 / n[c].max(1) as f32).collect::<Vec<f32>>();
        Some(ChannelStats { histogram: [norm(0), norm(1), norm(2)], saturated: [0, 1, 2].map(|c| sat[c] as f64 / n[c].max(1) as f64) })
    }

    /// Mean pixel value as a fraction of full scale (0..1). Subsamples for speed.
    pub fn mean_fraction(&self) -> f64 {
        let step = 4usize;
        let (mut sum, mut n) = (0f64, 0u64);
        for y in (0..self.height).step_by(step) {
            for x in (0..self.width).step_by(step) {
                sum += self.pixel(x, y) as f64;
                n += 1;
            }
        }
        if n == 0 { 0.0 } else { sum / n as f64 / self.format.full_scale() }
    }

    /// Fraction of (subsampled) pixels at full scale.
    pub fn saturated_fraction(&self) -> f64 {
        let max = self.format.full_scale() as u16;
        let (mut sat, mut n) = (0u64, 0u64);
        for y in (0..self.height).step_by(4) {
            for x in (0..self.width).step_by(4) {
                n += 1;
                if self.pixel(x, y) >= max { sat += 1; }
            }
        }
        if n == 0 { 0.0 } else { sat as f64 / n as f64 }
    }

    /// Normalised histogram (`bins` buckets over full scale; values sum to 1). Subsamples for speed.
    pub fn histogram(&self, bins: usize) -> Vec<f32> {
        let mut h = vec![0u32; bins];
        let full = self.format.full_scale() + 1.0;
        let mut n = 0u32;
        for y in (0..self.height).step_by(4) {
            for x in (0..self.width).step_by(4) {
                let b = ((self.pixel(x, y) as f64 / full) * bins as f64) as usize;
                h[b.min(bins - 1)] += 1;
                n += 1;
            }
        }
        h.into_iter().map(|c| c as f32 / n.max(1) as f32).collect()
    }

    /// Turns the picture 180 degrees in place: a lossless reversal of the pixels (each pixel's bytes stay together,
    /// nothing is resampled). A Bayer mosaic's pattern turns with it, so a recording made from the turned frame says
    /// the right pattern in its SER/FITS header (issue #81).
    ///
    /// Cheap on purpose, because this runs on the engine thread for every recorded frame while it is on: a 180-degree
    /// turn is exactly a reversal of the pixel order. For 8-bit data that is one `reverse` of the byte buffer; for
    /// 16-bit data the buffer is reversed and each pixel's two bytes swapped back, which is the same pixel reversal
    /// with the bytes of a pixel kept together. No allocation, two sequential passes, no per-pixel `copy_from_slice`.
    /// Measured by `bench_rotate180` (ignored test below).
    pub fn rotate180(&mut self) {
        let bpp = self.format.bytes_per_pixel();
        if bpp == 0 || self.data.len() != self.width as usize * self.height as usize * bpp {
            return;
        }
        match self.format {
            PixelFormat::Mono8 => self.data.reverse(),
            PixelFormat::Mono16 => {
                self.data.reverse();
                for px in self.data.chunks_exact_mut(2) {
                    px.swap(0, 1);
                }
            }
        }
        if let Some(p) = self.bayer {
            self.bayer = Some(p.rotated180(self.width, self.height));
        }
    }

    /// 8-bit copy (16-bit data is shifted down).
    pub fn to_mono8(&self) -> Vec<u8> {
        match self.format {
            PixelFormat::Mono8 => self.data.clone(),
            PixelFormat::Mono16 => self.data.chunks_exact(2).map(|c| c[1]).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_sums_to_one() {
        let f = Frame::new(8, 8, PixelFormat::Mono8, (0..64).map(|i| (i * 4) as u8).collect());
        let h = f.histogram(16);
        assert!((h.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        assert!(h[0] > 0.0);
    }

    #[test]
    fn mono16_pixel_and_mean() {
        let f = Frame::new(2, 1, PixelFormat::Mono16, vec![0xff, 0xff, 0x00, 0x00]);
        assert_eq!(f.pixel(0, 0), 65535);
        assert_eq!(f.pixel(1, 0), 0);
        assert_eq!(f.to_mono8(), vec![0xff, 0x00]);
    }

    #[test]
    fn rotate180_reverses_the_pixels_losslessly_and_twice_is_the_original() {
        // 16-bit, 3x2: pixels 1..6 in reading order; a turn maps (x, y) to (2-x, 1-y)
        let mut f = Frame::new(3, 2, PixelFormat::Mono16, [1u16, 2, 3, 4, 5, 6].iter().flat_map(|v| v.to_le_bytes()).collect());
        let orig = f.data.clone();
        f.rotate180();
        let px: Vec<u16> = f.data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(px, vec![6, 5, 4, 3, 2, 1]);
        f.rotate180();
        assert_eq!(f.data, orig);
        // 8-bit keeps one byte per pixel
        let mut g = Frame::new(2, 2, PixelFormat::Mono8, vec![10, 20, 30, 40]);
        g.rotate180();
        assert_eq!(g.data, vec![40, 30, 20, 10]);
    }

    #[test]
    fn rotate180_turns_the_bayer_pattern_with_the_picture() {
        // even sizes (every real colour sensor): the pattern swaps to its opposite corner
        assert_eq!(BayerPattern::Rggb.rotated180(1280, 960), BayerPattern::Bggr);
        assert_eq!(BayerPattern::Bggr.rotated180(1280, 960), BayerPattern::Rggb);
        assert_eq!(BayerPattern::Grbg.rotated180(1280, 960), BayerPattern::Gbrg);
        assert_eq!(BayerPattern::Gbrg.rotated180(1280, 960), BayerPattern::Grbg);
        // odd sizes: only the odd axis stays put
        assert_eq!(BayerPattern::Rggb.rotated180(1279, 960), BayerPattern::Gbrg);
        assert_eq!(BayerPattern::Rggb.rotated180(1280, 959), BayerPattern::Grbg);
        assert_eq!(BayerPattern::Rggb.rotated180(1279, 959), BayerPattern::Rggb);
        // the frame carries the turned pattern, so SER/FITS headers written from it are right
        let mut f = Frame::new(4, 4, PixelFormat::Mono16, vec![0; 32]);
        f.bayer = Some(BayerPattern::Rggb);
        f.rotate180();
        assert_eq!(f.bayer, Some(BayerPattern::Bggr));
        assert_eq!(f.bayer.unwrap().ser_color_id(), 11);
        f.rotate180();
        assert_eq!(f.bayer, Some(BayerPattern::Rggb), "a second turn restores the pattern");
    }

    /// The cost of turning a frame over on the engine thread (issue #81): `cargo test --release -p skyctl-core bench_rotate180 -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_rotate180() {
        use std::time::Instant;
        for (w, h, fmt) in [(1280u32, 960u32, PixelFormat::Mono16), (3000, 2000, PixelFormat::Mono16), (1280, 960, PixelFormat::Mono8), (3000, 2000, PixelFormat::Mono8)] {
            let bpp = fmt.bytes_per_pixel();
            let mut f = Frame::new(w, h, fmt, (0..w as usize * h as usize * bpp).map(|i| (i % 251) as u8).collect());
            let n = 20;
            let t = Instant::now();
            for _ in 0..n {
                f.rotate180();
                std::hint::black_box(&f.data);
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0 / n as f64;
            println!("rotate180 {w}x{h} {fmt:?} ({:.1} MB): {ms:.2} ms/frame, at most {:.0} fps spent turning", f.data.len() as f64 / 1e6, 1000.0 / ms);
        }
    }

    #[test]
    fn bayer_layouts_and_crop_shifts() {
        assert_eq!(BayerPattern::Rggb.block(), [0, 1, 1, 2]);
        assert_eq!(BayerPattern::Rggb.shifted(1, 0), BayerPattern::Grbg);
        assert_eq!(BayerPattern::Rggb.shifted(0, 1), BayerPattern::Gbrg);
        assert_eq!(BayerPattern::Rggb.shifted(1, 1), BayerPattern::Bggr);
        assert_eq!(BayerPattern::Rggb.shifted(2, 2), BayerPattern::Rggb);
        assert_eq!(BayerPattern::Bggr.ser_color_id(), 11);
    }
}

#[cfg(test)]
mod stats_tests {
    use super::*;

    #[test]
    fn the_one_pass_statistics_equal_the_three_separate_ones() {
        for (w, h, fmt) in [(37u32, 29u32, PixelFormat::Mono16), (64, 48, PixelFormat::Mono8), (1944, 1472, PixelFormat::Mono16)] {
            let bpp = fmt.bytes_per_pixel();
            let mut data = vec![0u8; w as usize * h as usize * bpp];
            let mut s = 12345u32;
            for px in data.chunks_exact_mut(bpp) {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                let v = ((s >> 8) % if bpp == 2 { 65536 } else { 256 }) as u32;
                if bpp == 2 { px.copy_from_slice(&(v as u16).to_le_bytes()) } else { px[0] = v as u8 }
            }
            let f = Frame::new(w, h, fmt, data);
            let st = f.stats(64);
            assert!((st.mean - f.mean_fraction()).abs() < 1e-12, "{w}x{h}");
            assert!((st.saturated - f.saturated_fraction()).abs() < 1e-12);
            assert_eq!(st.histogram, f.histogram(64));
        }
    }

    #[test]
    fn the_peak_sees_a_small_bright_target_that_the_mean_and_saturation_miss() {
        // a 25 px disc (0.16 % of a 1280x960 frame) at 90 % of full scale on a 1 % sky
        let (w, h) = (1280usize, 960usize);
        let mut data = vec![0u8; w * h * 2];
        for y in 0..h { for x in 0..w {
            let d = ((x as f64 - 640.0).powi(2) + (y as f64 - 480.0).powi(2)).sqrt();
            let v: u16 = if d < 25.0 { 59000 } else { 650 };
            data[2 * (y * w + x)..2 * (y * w + x) + 2].copy_from_slice(&v.to_le_bytes());
        } }
        let st = Frame::new(w as u32, h as u32, PixelFormat::Mono16, data).stats(64);
        assert!(st.mean < 0.03, "the mean is the sky: {}", st.mean);
        assert!(st.peak > 0.89 && st.peak <= 0.92, "the peak is the planet: {}", st.peak);
        // a frame with the planet clipped has a peak at full scale
        let mut f = Frame::new(32, 32, PixelFormat::Mono16, vec![0xFF; 32 * 32 * 2]);
        assert_eq!(f.stats(64).peak, 1.0);
        f.data.iter_mut().for_each(|b| *b = 0);
        assert!(f.stats(64).peak < 0.01);
    }

    #[test]
    fn channel_histograms_follow_the_pattern_and_mono_has_none() {
        // 32x32 mosaic: every R site 60000, G 20000, B 65535 (clipped), for each pattern
        for pat in [BayerPattern::Rggb, BayerPattern::Bggr, BayerPattern::Grbg, BayerPattern::Gbrg] {
            let block = pat.block();
            let mut data = vec![0u8; 32 * 32 * 2];
            for y in 0..32usize {
                for x in 0..32usize {
                    let v: u16 = match block[(y & 1) * 2 + (x & 1)] { 0 => 60000, 1 => 20000, _ => 65535 };
                    data[2 * (y * 32 + x)..2 * (y * 32 + x) + 2].copy_from_slice(&v.to_le_bytes());
                }
            }
            let mut f = Frame::new(32, 32, PixelFormat::Mono16, data);
            assert!(f.stats(64).channels.is_none());
            f.bayer = Some(pat);
            let c = f.stats(64).channels.expect("colour frame has channel stats");
            for (ch, bin) in [(0usize, 60000 * 64 / 65536), (1, 20000 * 64 / 65536), (2, 63)] {
                assert!((c.histogram[ch].iter().sum::<f32>() - 1.0).abs() < 1e-5, "{pat:?} channel {ch} sums to one");
                assert!((c.histogram[ch][bin] - 1.0).abs() < 1e-5, "{pat:?} channel {ch} sits in bin {bin}");
            }
            assert_eq!(c.saturated, [0.0, 0.0, 1.0]);
        }
    }
}
