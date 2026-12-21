//! The checkpoint of a live stack: a small versioned binary file that resumes a stack exactly (bit for bit).
//!
//! Little endian throughout:
//!   magic "SKYLIVE\0" (8), version u32 (1), width u32, height u32, layout u8 (0 mono, 8..=11 Bayer ColorID), planes u8,
//!   has_m2 u8, reserved u8, frames_added u32, rejected u32 x3 (by `Reason::ALL`), exposure_s f64, rms_sum f64, clipped u64,
//!   sky_ref f32 x3, nref u32, then nref x (x f32, y f32, flux f32), then per plane: mean f32 x (w*h), m2 f32 x (w*h) when
//!   has_m2, count u16 x (w*h); last, an FNV-1a 64 checksum (u64) of every byte before it.
//! The writer does not make the file atomic: write to a `.part` file, sync and rename, as the other writes of the box do.

use super::{LiveConfig, LiveError, LiveStack, Plane};
use super::stars::Star;
use crate::colour::Bayer;
use std::io::{Read, Write};

const MAGIC: &[u8; 8] = b"SKYLIVE\0";
pub const VERSION: u32 = 1;

struct Fnv<T>(T, u64);
impl<W: Write> Fnv<W> {
    fn put(&mut self, b: &[u8]) -> std::io::Result<()> {
        for &x in b {
            self.1 = (self.1 ^ x as u64).wrapping_mul(0x100000001b3);
        }
        self.0.write_all(b)
    }
}
impl<R: Read> Fnv<R> {
    fn take(&mut self, b: &mut [u8]) -> Result<(), LiveError> {
        self.0.read_exact(b).map_err(|e| if e.kind() == std::io::ErrorKind::UnexpectedEof { LiveError::Checkpoint("truncated".into()) } else { e.into() })?;
        for &x in b.iter() {
            self.1 = (self.1 ^ x as u64).wrapping_mul(0x100000001b3);
        }
        Ok(())
    }
    fn u32(&mut self) -> Result<u32, LiveError> { let mut b = [0; 4]; self.take(&mut b)?; Ok(u32::from_le_bytes(b)) }
    fn f32(&mut self) -> Result<f32, LiveError> { let mut b = [0; 4]; self.take(&mut b)?; Ok(f32::from_le_bytes(b)) }
    fn f64(&mut self) -> Result<f64, LiveError> { let mut b = [0; 8]; self.take(&mut b)?; Ok(f64::from_le_bytes(b)) }
    fn u64(&mut self) -> Result<u64, LiveError> { let mut b = [0; 8]; self.take(&mut b)?; Ok(u64::from_le_bytes(b)) }
    fn u8(&mut self) -> Result<u8, LiveError> { let mut b = [0; 1]; self.take(&mut b)?; Ok(b[0]) }
}

const CHUNK: usize = 64 * 1024;

impl LiveStack {
    pub fn write_checkpoint<W: Write>(&self, w: W) -> Result<(), LiveError> {
        let cfg = self.config();
        let mut o = Fnv(std::io::BufWriter::with_capacity(CHUNK, w), 0xcbf29ce484222325);
        o.put(MAGIC)?;
        o.put(&VERSION.to_le_bytes())?;
        o.put(&(cfg.width as u32).to_le_bytes())?;
        o.put(&(cfg.height as u32).to_le_bytes())?;
        o.put(&[match cfg.layout { super::Layout::Mono => 0, super::Layout::Bayer(b) => b.id() as u8 }, self.planes.len() as u8, cfg.sigma_clip.is_some() as u8, 0])?;
        o.put(&self.stats.frames_added.to_le_bytes())?;
        for r in self.stats.rejected_by_reason {
            o.put(&r.to_le_bytes())?;
        }
        o.put(&self.stats.exposure_s.to_le_bytes())?;
        o.put(&self.rms_sum.to_le_bytes())?;
        o.put(&self.stats.clipped_pixels.to_le_bytes())?;
        for s in self.sky_ref {
            o.put(&s.to_le_bytes())?;
        }
        o.put(&(self.reference.len() as u32).to_le_bytes())?;
        for s in &self.reference {
            o.put(&s.x.to_le_bytes())?;
            o.put(&s.y.to_le_bytes())?;
            o.put(&s.flux.to_le_bytes())?;
        }
        let mut buf = Vec::with_capacity(CHUNK);
        for p in &self.planes {
            for v in [&p.mean, &p.m2] {
                for ch in v.chunks(CHUNK / 4) {
                    buf.clear();
                    ch.iter().for_each(|x| buf.extend_from_slice(&x.to_le_bytes()));
                    o.put(&buf)?;
                }
            }
            for ch in p.n.chunks(CHUNK / 2) {
                buf.clear();
                ch.iter().for_each(|x| buf.extend_from_slice(&x.to_le_bytes()));
                o.put(&buf)?;
            }
        }
        let sum = o.1;
        o.0.write_all(&sum.to_le_bytes())?;
        o.0.flush()?;
        Ok(())
    }

    /// Resume a stack from a checkpoint. `cfg` must have the checkpoint's size and layout and the same choice of sigma clipping
    /// (its other settings may differ). Calibration is not saved: set it again.
    pub fn resume<R: Read>(r: R, cfg: LiveConfig) -> Result<LiveStack, LiveError> {
        let mut i = Fnv(r, 0xcbf29ce484222325);
        let mut magic = [0u8; 8];
        i.take(&mut magic)?;
        if &magic != MAGIC {
            return Err(LiveError::Checkpoint("not a live stack checkpoint".into()));
        }
        let ver = i.u32()?;
        if ver != VERSION {
            return Err(LiveError::Checkpoint(format!("version {ver} is not supported")));
        }
        let (w, h) = (i.u32()? as usize, i.u32()? as usize);
        let (layout, planes, has_m2, _) = (i.u8()?, i.u8()? as usize, i.u8()? != 0, i.u8()?);
        let want = match cfg.layout { super::Layout::Mono => 0, super::Layout::Bayer(b) => b.id() as u8 };
        if (w, h) != (cfg.width, cfg.height) || layout != want || planes != cfg.planes() || has_m2 != cfg.sigma_clip.is_some() {
            return Err(LiveError::Checkpoint("the checkpoint does not match the configuration".into()));
        }
        if layout != 0 && Bayer::from_id(layout as u32).is_none() {
            return Err(LiveError::Checkpoint("unknown layout".into()));
        }
        let mut st = LiveStack::new(cfg)?;
        st.stats.frames_added = i.u32()?;
        for r in st.stats.rejected_by_reason.iter_mut() {
            *r = i.u32()?;
        }
        st.stats.frames_rejected = st.stats.rejected_by_reason.iter().sum();
        st.stats.exposure_s = i.f64()?;
        st.rms_sum = i.f64()?;
        st.stats.clipped_pixels = i.u64()?;
        for s in st.sky_ref.iter_mut() {
            *s = i.f32()?;
        }
        let nref = i.u32()? as usize;
        if nref > 100_000 {
            return Err(LiveError::Checkpoint("implausible star count".into()));
        }
        let mut stars = Vec::with_capacity(nref);
        for _ in 0..nref {
            stars.push(Star { x: i.f32()?, y: i.f32()?, flux: i.f32()? });
        }
        let len = w * h;
        let mut buf = vec![0u8; CHUNK];
        for p in st.planes.iter_mut() {
            let Plane { mean, m2, n } = p;
            for v in [mean, m2] {
                for ch in v.chunks_mut(CHUNK / 4) {
                    i.take(&mut buf[..ch.len() * 4])?;
                    for (x, b) in ch.iter_mut().zip(buf.chunks_exact(4)) {
                        *x = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                    }
                }
            }
            for ch in n.chunks_mut(CHUNK / 2) {
                i.take(&mut buf[..ch.len() * 2])?;
                for (x, b) in ch.iter_mut().zip(buf.chunks_exact(2)) {
                    *x = u16::from_le_bytes([b[0], b[1]]);
                }
            }
            debug_assert_eq!(n.len(), len);
        }
        let expect = i.1;
        let mut tail = [0u8; 8];
        i.0.read_exact(&mut tail).map_err(|_| LiveError::Checkpoint("truncated".into()))?;
        if u64::from_le_bytes(tail) != expect {
            return Err(LiveError::Checkpoint("checksum mismatch".into()));
        }
        if st.stats.frames_added > 0 {
            st.set_reference(stars);
            let n = st.stats.frames_added as f64;
            st.stats.align_rms_px = st.rms_sum / n;
        }
        Ok(st)
    }
}
