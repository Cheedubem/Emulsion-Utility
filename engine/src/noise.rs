//! Grain generator. Pure Rust, no dependencies, so it can be tested anywhere.
//!
//! Output is premultiplied BGRA (0xAARRGGBB as a u32) ready for a layered
//! window. The grain is signed: positive values become white specks and
//! negative values black specks, each with an alpha that follows the noise
//! strength. Alpha-blended over the desktop this brightens and darkens
//! evenly, which is what dithers banding (same idea as soft-light in the
//! Chrome extension, which Windows cannot do against the desktop).

pub struct Params {
    /// 0..=100, overall strength.
    pub intensity: f32,
    /// Grain size in screen pixels, 1.0 and up.
    pub size: f32,
    /// 20..=200 (percent), how wide the noise spread is.
    pub contrast: f32,
    /// 0..=3, blur applied to the grain.
    pub softness: f32,
    /// true = gray grain, false = coloured grain.
    pub mono: bool,
    /// -100..=100. Negative = more dark specks, positive = more light specks.
    pub balance: f32,
    /// 10..=100 (percent) of pixels that carry grain. 100 = full coverage.
    pub density: f32,
    /// 0..=100 (percent). How coloured the grain is in colour mode.
    pub chroma: f32,
}

/// Small xorshift64* generator. Quality is plenty for visual noise.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }
    /// Uniform in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
    /// Bell-curve-ish value in [0, 1): the average of three uniforms,
    /// the same shape the Chrome extension uses.
    pub fn gauss(&mut self) -> f32 {
        (self.f32() + self.f32() + self.f32()) / 3.0
    }
}

/// Separable box blur on interleaved channel data.
fn blur(v: &mut Vec<f32>, w: usize, h: usize, ch: usize, r: usize) {
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0f32; v.len()];
    let n = (2 * r + 1) as f32;
    // Horizontal pass.
    for y in 0..h {
        for c in 0..ch {
            for x in 0..w {
                let mut sum = 0.0;
                for k in -(r as isize)..=(r as isize) {
                    let xx = (x as isize + k).clamp(0, w as isize - 1) as usize;
                    sum += v[(y * w + xx) * ch + c];
                }
                tmp[(y * w + x) * ch + c] = sum / n;
            }
        }
    }
    // Vertical pass.
    for y in 0..h {
        for c in 0..ch {
            for x in 0..w {
                let mut sum = 0.0;
                for k in -(r as isize)..=(r as isize) {
                    let yy = (y as isize + k).clamp(0, h as isize - 1) as usize;
                    sum += tmp[(yy * w + x) * ch + c];
                }
                v[(y * w + x) * ch + c] = sum / n;
            }
        }
    }
}

/// Fills `out` (bw * bh premultiplied BGRA pixels) with fresh grain.
pub fn render(out: &mut [u32], bw: usize, bh: usize, p: &Params, rng: &mut Rng) {
    assert!(out.len() >= bw * bh);
    let size = p.size.max(1.0);
    // Noise is made at low resolution and scaled up with smooth blending,
    // so "size 2.5" really means 2.5 pixel grains without uneven blocks.
    let lw = (bw as f32 / size).ceil() as usize + 2;
    let lh = (bh as f32 / size).ceil() as usize + 2;
    let ch = if p.mono { 1 } else { 3 };

    let spread = 400.0 * (p.contrast / 100.0);
    let bias = p.balance.clamp(-100.0, 100.0) / 100.0 * 50.0;
    let keep = (p.density / 100.0).clamp(0.0, 1.0);
    let chroma = (p.chroma / 100.0).clamp(0.0, 1.0);
    let mut vals = vec![0f32; lw * lh * ch];
    let draw = |rng: &mut Rng| ((rng.gauss() - 0.5) * spread + bias).clamp(-128.0, 127.0);
    for px in vals.chunks_mut(ch) {
        // Sparse grain: most pixels get no grain at all.
        if rng.f32() >= keep {
            continue;
        }
        for v in px.iter_mut() {
            *v = draw(rng);
        }
        if ch == 3 {
            // Pull the three channels toward their average to make the grain greyer.
            let m = (px[0] + px[1] + px[2]) / 3.0;
            for v in px.iter_mut() {
                *v = m + chroma * (*v - m);
            }
        }
    }
    blur(&mut vals, lw, lh, ch, p.softness.round().clamp(0.0, 3.0) as usize);

    // Peak alpha is 60% at intensity 100.
    let amp = (p.intensity / 100.0).clamp(0.0, 1.0) * 0.6 * 255.0 / 128.0;

    // For every output column: left sample, right sample and blend weight.
    // Blending (instead of copying the nearest sample) keeps fractional sizes
    // such as 1.5 free of uneven 1px / 2px blocks. At size 1 it changes nothing.
    let cols: Vec<(usize, usize, f32)> = (0..bw)
        .map(|x| {
            let f = x as f32 / size;
            let x0 = (f as usize).min(lw - 1);
            (x0, (x0 + 1).min(lw - 1), (f - x0 as f32).min(1.0))
        })
        .collect();

    let mut sm = [0f32; 3];
    for y in 0..bh {
        let f = y as f32 / size;
        let y0 = (f as usize).min(lh - 1);
        let y1 = (y0 + 1).min(lh - 1);
        let ty = (f - y0 as f32).min(1.0);
        let row = &mut out[y * bw..(y + 1) * bw];
        for (x, px) in row.iter_mut().enumerate() {
            let (x0, x1, tx) = cols[x];
            for c in 0..ch {
                let at = |yy: usize, xx: usize| vals[(yy * lw + xx) * ch + c];
                let top = at(y0, x0) * (1.0 - tx) + at(y0, x1) * tx;
                let bot = at(y1, x0) * (1.0 - tx) + at(y1, x1) * tx;
                sm[c] = top * (1.0 - ty) + bot * ty;
            }
            if p.mono {
                let d = sm[0];
                let a = (d.abs() * amp).min(255.0) as u32;
                let c = if d > 0.0 { a } else { 0 };
                *px = (a << 24) | (c << 16) | (c << 8) | c;
            } else {
                let (dr, dg, db) = (sm[0], sm[1], sm[2]);
                let a = (((dr.abs() + dg.abs() + db.abs()) / 3.0) * amp).min(255.0);
                let pm = |d: f32| (((128.0 + d).clamp(0.0, 255.0)) * a / 255.0) as u32;
                *px = ((a as u32) << 24) | (pm(dr) << 16) | (pm(dg) << 8) | pm(db);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(p: &Params) -> Vec<u32> {
        let mut out = vec![0u32; 64 * 48];
        render(&mut out, 64, 48, p, &mut Rng::new(42));
        out
    }

    fn params() -> Params {
        Params { intensity: 35.0, size: 1.5, contrast: 100.0, softness: 0.0, mono: true, balance: 0.0, density: 100.0, chroma: 100.0 }
    }

    #[test]
    fn zero_intensity_is_invisible() {
        let out = run(&Params { intensity: 0.0, ..params() });
        assert!(out.iter().all(|&p| p >> 24 == 0));
    }

    #[test]
    fn premultiplied_channels_never_exceed_alpha() {
        for mono in [true, false] {
            let out = run(&Params { intensity: 100.0, contrast: 200.0, mono, ..params() });
            for p in out {
                let a = p >> 24;
                assert!((p >> 16) & 255 <= a && (p >> 8) & 255 <= a && p & 255 <= a);
            }
        }
    }

    #[test]
    fn grain_is_visible_but_subtle_at_default() {
        let out = run(&params());
        let mean = out.iter().map(|&p| (p >> 24) as f32).sum::<f32>() / out.len() as f32;
        assert!(mean > 5.0 && mean < 40.0, "mean alpha {mean}");
    }

    #[test]
    fn both_light_and_dark_specks_exist() {
        let out = run(&params());
        assert!(out.iter().any(|&p| p >> 24 > 10 && p & 255 > 10));
        assert!(out.iter().any(|&p| p >> 24 > 10 && p & 255 == 0));
    }

    #[test]
    fn larger_grain_is_smoother_between_neighbours() {
        let jump = |v: &Vec<u32>| {
            let mut sum = 0u64;
            for y in 0..48 {
                for x in 0..63 {
                    sum += ((v[y * 64 + x] >> 24) as i64 - (v[y * 64 + x + 1] >> 24) as i64).unsigned_abs();
                }
            }
            sum
        };
        let fine = run(&Params { size: 1.0, ..params() });
        let coarse = run(&Params { size: 4.0, ..params() });
        assert!(jump(&coarse) * 2 < jump(&fine));
    }

    #[test]
    fn fractional_size_has_no_uneven_blocks() {
        // With copying, size 1.5 gave runs of 1 and 2 identical pixels.
        // With blending, neighbouring pixels are almost never exactly equal.
        let out = run(&Params { size: 1.5, intensity: 100.0, ..params() });
        let equal = out.windows(2).filter(|w| w[0] == w[1] && w[0] >> 24 > 0).count();
        assert!(equal < out.len() / 20, "{equal} equal neighbours");
    }

    #[test]
    fn softness_reduces_peak_alpha() {
        let sharp = run(&Params { intensity: 100.0, ..params() });
        let soft = run(&Params { intensity: 100.0, softness: 3.0, ..params() });
        let peak = |v: &Vec<u32>| v.iter().map(|&p| p >> 24).max().unwrap();
        assert!(peak(&soft) < peak(&sharp));
    }

    fn count(v: &Vec<u32>, f: impl Fn(u32) -> bool) -> usize {
        v.iter().filter(|&&p| f(p)).count()
    }

    #[test]
    fn balance_shifts_toward_light_or_dark_specks() {
        let light = |p: u32| p >> 24 > 6 && p & 255 > 6;
        let dark = |p: u32| p >> 24 > 6 && p & 255 == 0;
        let up = run(&Params { balance: 100.0, ..params() });
        let down = run(&Params { balance: -100.0, ..params() });
        assert!(count(&up, light) > count(&up, dark));
        assert!(count(&down, dark) > count(&down, light));
    }

    #[test]
    fn density_makes_grain_sparse() {
        let full = run(&params());
        let sparse = run(&Params { density: 30.0, ..params() });
        let lit = |p: u32| p >> 24 > 0;
        assert!(count(&sparse, lit) < count(&full, lit) * 6 / 10);
    }

    #[test]
    fn zero_chroma_gives_grey_colour_grain() {
        let out = run(&Params { mono: false, chroma: 0.0, ..params() });
        for p in out {
            let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
            assert!(r.abs_diff(g) <= 1 && g.abs_diff(b) <= 1);
        }
    }

    #[test]
    fn full_chroma_gives_coloured_grain() {
        let out = run(&Params { mono: false, chroma: 100.0, intensity: 100.0, ..params() });
        assert!(out.iter().any(|&p| ((p >> 16) & 255).abs_diff(p & 255) > 8));
    }
}
