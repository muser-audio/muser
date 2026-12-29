//! 不整齐的泛音：把波表现在那一帧拆成一个个泛音，每个泛音自己走——拉开、挪开、打散、吸到一个和弦上，各自落下去、各自一呼一吸、一个个进来。
//!
//! 旋钮全是 0 的时候和直接读波表一样，所以能从一个普通的音色慢慢走到钟、玻璃、一团云，再走回来。

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use manguebyte::dsp::wavetable::Wavetable;

use crate::yinse_synth::{dice, Snap, MAX_UNISON};

/// 隔这么多个样本重算一次（泛音多，每一小段都算太费）；调制到这里也还是一秒一千多次。
pub const EVERY: usize = 64;
/// 一个音最多同时响多少个泛音（齐奏的几个声部分着用）。
const MODES: usize = 256;
const LANES: usize = 8;
/// 耳朵认音高主要听头这么多个。
const HEARD: usize = 12;
/// 能调制的几样（`oscN.stretch` …）。
pub const MOVES: [&str; 5] = ["stretch", "shift", "scatter", "pull", "breathe"];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Partials {
    /// 越往上拉得越开（负的：挤拢）：第 n 个泛音在 n 的 1 + stretch 次方倍。0.02 钢琴的低音弦，0.1 以后是钟，-0.5 挤成一团。
    pub stretch: f64,
    /// 第一个以外的都往上挪这么多倍的基音：0.5 空心的、金属的，整数又整齐了。
    pub shift: f64,
    /// 每个泛音随机偏多少（1 最多半个八度），第一个不动；`seed` 换一种偏法。
    pub scatter: f64,
    pub seed: u32,
    /// 把泛音吸到这几个音上（弹的键往上几个半音，0 … 11），吸几成：一个键响出一个和弦。
    pub notes: Vec<u8>,
    pub pull: f64,
    /// 第一个泛音几秒落下去 60 dB（0：不落），高的比它快多少（0 一样快，1 按平方）。
    pub decay: f64,
    pub damp: f64,
    /// 一个个进来，从低到高一共用几秒（负的：从高到低）。
    pub roll: f64,
    /// 各自一轻一重，多深、一秒几回。
    pub breathe: f64,
    pub rate: f64,
    /// 各站各的左右。
    pub wide: f64,
}

impl Default for Partials {
    fn default() -> Self {
        Self {
            stretch: 0.0,
            shift: 0.0,
            scatter: 0.0,
            seed: 1,
            notes: Vec::new(),
            pull: 0.0,
            decay: 0.0,
            damp: 0.5,
            roll: 0.0,
            breathe: 0.0,
            rate: 0.5,
            wide: 0.0,
        }
    }
}

/// 一张波表每一帧的泛音（实部、虚部；第 n 个在 n - 1）。
pub type Spectrum = Vec<Vec<(f32, f32)>>;

pub fn spectrum(table: &Wavetable) -> Spectrum {
    let len = table.frame_len().next_power_of_two().clamp(64, 2048);
    (0..table.num_frames())
        .map(|f| {
            let (mut re, mut im) = ((0..len).map(|k| table.read(0, f as f64, k as f64 / len as f64)).collect::<Vec<_>>(), vec![0.0; len]);
            crate::yssinger::fft(&mut re, &mut im, false);
            (1..=MODES.min(len / 2 - 1)).map(|n| ((re[n] * 2.0 / len as f64) as f32, (im[n] * 2.0 / len as f64) as f32)).collect()
        })
        .collect()
}

/// 这一小段：各个齐奏声部每个样本转几圈、左右多响，读到第几帧，旋钮（调制已经加上了，照 [`MOVES`] 的顺序）。
pub struct Turn<'a> {
    pub inc: &'a [f64],
    pub gain: &'a [(f64, f64)],
    pub position: f64,
    pub moves: [f64; 5],
    pub rate: f64,
}

#[derive(Clone)]
pub struct PartialsState {
    n: usize,
    /// 每个泛音转到哪、一个样本转多少、多响（跟着波表的相位）、这一段每个样本变多少、左右。
    re: [f32; MODES],
    im: [f32; MODES],
    wr: [f32; MODES],
    wi: [f32; MODES],
    ar: [f32; MODES],
    ai: [f32; MODES],
    dr: [f32; MODES],
    di: [f32; MODES],
    left: [f32; MODES],
    right: [f32; MODES],
    /// 每个泛音是第一个的几倍高：旋钮动了才重算。
    ratio: [f64; MODES],
    /// 头几个泛音偏了多少（八度，吸到和弦上以前）：认音高靠它们。
    off: [f64; HEARD],
    seen: [f64; 4],
    age: f64,
    seed: u64,
    fresh: bool,
}

impl PartialsState {
    pub fn new() -> Self {
        let z = [0.0; MODES];
        Self {
            n: 0,
            re: z,
            im: z,
            wr: z,
            wi: z,
            ar: z,
            ai: z,
            dr: z,
            di: z,
            left: z,
            right: z,
            ratio: [1.0; MODES],
            off: [0.0; HEARD],
            seen: [f64::NAN; 4],
            age: 0.0,
            seed: 0,
            fresh: true,
        }
    }

    /// 新的一个音。`phase`：各个齐奏声部从一圈的哪儿开始（还在响的：接着转，不从头来）。
    pub fn start(&mut self, phase: Option<&[f64; MAX_UNISON]>, voices: usize, seed: f64) {
        (self.age, self.seed) = (0.0, seed.to_bits());
        if let Some(phase) = phase {
            let each = each(voices);
            for (i, (re, im)) in self.re.iter_mut().zip(&mut self.im).enumerate() {
                let (sin, cos) = (TAU * phase[(i / each).min(voices - 1)] * (i % each + 1) as f64).sin_cos();
                (*re, *im) = (cos as f32, sin as f32);
            }
            self.fresh = true;
        }
    }

    pub fn control(&mut self, p: &Partials, table: &Spectrum, t: &Turn) {
        let (voices, each) = (t.inc.len(), each(t.inc.len()));
        let [stretch, shift, scatter, pull, breathe] = t.moves;
        let seen = [stretch.clamp(-0.95, 2.0), shift.clamp(-0.9, 12.0), scatter.clamp(0.0, 2.0), pull.clamp(0.0, 1.0)];
        if seen != self.seen {
            self.seen = seen;
            let snap = Snap { notes: p.notes.clone(), root: None };
            for (i, r) in self.ratio[..each].iter_mut().enumerate().skip(1) {
                let n = i as f64 + 1.0;
                *r = (n.powf(1.0 + seen[0]) + seen[1]).max(0.1) * (seen[2] * (dice(u64::from(p.seed), i as u64) - 0.5)).exp2();
                if let Some(off) = self.off.get_mut(i) {
                    *off = (*r / n).log2();
                }
                if seen[3] > 0.0 && !p.notes.is_empty() {
                    let up = 12.0 * r.log2();
                    *r = ((up + (snap.near(0.0, up) - up) * seen[3]) / 12.0).exp2();
                }
            }
        }
        let last = table.len() - 1;
        let at = t.position.clamp(0.0, last as f64);
        let (lo, x) = (at as usize, at.fract() as f32);
        let (a, b) = (&table[lo], &table[(lo + 1).min(last)]);
        let back = if p.notes.is_empty() { 1.0 } else { 1.0 - seen[3] };
        let tune = (-back * heard(&self.off, a, t.inc[0] * t.rate)).exp2();
        let (top, breathe) = (0.46 * t.rate, breathe.clamp(0.0, 1.0));
        let used = self.n;
        self.n = 0;
        for u in 0..voices {
            for i in 0..each {
                let (k, r) = (u * each + i, self.ratio[i]);
                let inc = t.inc[u] * r * tune;
                let hz = inc * t.rate;
                // 快到顶的淡掉（`rate` 是过采样以后的：一半的一半才是听得见的顶）
                let mut much = if i < a.len() { ((0.5 * top - hz) / (0.04 * top)).clamp(0.0, 1.0) } else { 0.0 };
                // 听得见的多半在头三十几个里：按八度排队，不然高处的一下子全挤在一起
                let turn = ((i as f64 + 1.0).log2() / 6.0).min(1.0);
                let wait = p.roll.abs() * if p.roll < 0.0 { 1.0 - turn } else { turn };
                if wait > 0.0 {
                    much *= ((self.age - wait) / 0.03).clamp(0.0, 1.0);
                }
                if much > 0.0 && p.decay > 0.0 {
                    // 进来了才开始落
                    much *= (-6.91 * (self.age - wait) / p.decay * r.max(0.2).powf(2.0 * p.damp)).exp();
                }
                if much > 0.0 && breathe > 0.0 {
                    let own = self.seed ^ ((k as u64) << 32);
                    let at = self.age * p.rate * (0.6 + 0.8 * dice(own, 0)) + dice(own, 1);
                    let (from, to, x) = (dice(own, 2 + at as u64), dice(own, 3 + at as u64), at.fract());
                    // 一头轻到没有，一头响一倍：平均还是那么响
                    much *= 1.0 - breathe + breathe * 1.7 * (from + (to - from) * x * x * (3.0 - 2.0 * x)).powi(2) * 1.6;
                }
                let (mut re, mut im) = (0.0, 0.0);
                if much > 1e-5 {
                    let g = much as f32;
                    (re, im) = ((a[i].0 + (b[i].0 - a[i].0) * x) * g, (a[i].1 + (b[i].1 - a[i].1) * x) * g);
                    self.n = k + 1;
                }
                if self.fresh {
                    (self.ar[k], self.ai[k]) = (re, im);
                }
                let per = 1.0 / EVERY as f32;
                (self.dr[k], self.di[k]) = ((re - self.ar[k]) * per, (im - self.ai[k]) * per);
                // 还没声的也得给它转速：几个一组一起转的，转速是 0 就把相位抹掉了
                let (sin, cos) = (TAU * inc.min(0.49)).sin_cos();
                (self.wr[k], self.wi[k]) = (cos as f32, sin as f32);
                // 转久了大小会走一点：拉回 1
                let keep = 1.5 - 0.5 * (self.re[k] * self.re[k] + self.im[k] * self.im[k]);
                (self.re[k], self.im[k]) = (self.re[k] * keep, self.im[k] * keep);
                let pan = if i == 0 { 0.0 } else { p.wide.clamp(0.0, 1.0) * (i as f64 * 2.4).sin() };
                let (l, r) = (((1.0 - pan) * PI / 4.0).sin(), ((1.0 + pan) * PI / 4.0).sin());
                let two = std::f64::consts::SQRT_2;
                (self.left[k], self.right[k]) = ((t.gain[u].0 * l * two) as f32, (t.gain[u].1 * r * two) as f32);
            }
        }
        // 刚没声的那些还要这一段才走到 0
        self.n = self.n.max(used.min(voices * each));
        self.fresh = false;
        self.age += EVERY as f64 / t.rate;
    }

    /// 一个样本：左、右、给别的振荡器听的那一路。
    #[inline]
    pub fn tick(&mut self) -> [f64; 3] {
        let n = self.n.div_ceil(LANES);
        let (mut l, mut r, mut m) = ([0.0f32; LANES], [0.0f32; LANES], [0.0f32; LANES]);
        let (re, im) = (self.re.as_chunks_mut::<LANES>().0, self.im.as_chunks_mut::<LANES>().0);
        let (ar, ai) = (self.ar.as_chunks_mut::<LANES>().0, self.ai.as_chunks_mut::<LANES>().0);
        let (wr, wi, dr, di) = (self.wr.as_chunks::<LANES>().0, self.wi.as_chunks::<LANES>().0, self.dr.as_chunks::<LANES>().0, self.di.as_chunks::<LANES>().0);
        let (left, right) = (self.left.as_chunks::<LANES>().0, self.right.as_chunks::<LANES>().0);
        for k in 0..n {
            for j in 0..LANES {
                let (x, y) = (re[k][j], im[k][j]);
                let s = ar[k][j] * x - ai[k][j] * y;
                l[j] += s * left[k][j];
                r[j] += s * right[k][j];
                m[j] += s;
                re[k][j] = wr[k][j] * x - wi[k][j] * y;
                im[k][j] = wi[k][j] * x + wr[k][j] * y;
                ar[k][j] += dr[k][j];
                ai[k][j] += di[k][j];
            }
        }
        [l, r, m].map(|c| f64::from(c.iter().sum::<f32>()))
    }
}

/// 泛音偏了以后听起来高了多少（八度）。耳朵拿一排整齐的泛音去对：几百赫兹的最算数；偏过 3% 的渐渐不算，过 8% 就当是另一个声音了——
/// 所以拉开一点的弦要整个放低（调琴的人也这么调），拉成钟就还听第一个。
fn heard(off: &[f64; HEARD], table: &[(f32, f32)], hz: f64) -> f64 {
    // 那排整齐的泛音跟着听到的音高走，偏多少是对着它说的：来回对几遍
    (0..4).fold(0.0, |heard, _| {
        let (mut sum, mut all) = (0.0, 1e-9);
        for (i, (off, (re, im))) in off.iter().zip(table).enumerate() {
            let khz = hz * (i as f64 + 1.0) / 1000.0;
            let near = ((0.111 - (off - heard).abs()) / 0.068).clamp(0.0, 1.0);
            let w = near * (f64::from(re * re + im * im) / (1.0 + 0.07 * (khz / 0.7 - 0.7 / khz).powi(2))).powf(0.75);
            (sum, all) = (sum + w * off, all + w);
        }
        sum / all
    })
}

/// 一个齐奏声部分到几个泛音。
fn each(voices: usize) -> usize {
    MODES / voices.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 拉开一点的弦听起来高了，要放低；拉成钟就听第一个，不动。
    #[test]
    fn a_stiff_string_stays_in_tune() {
        let saw: Vec<(f32, f32)> = (1..=40).map(|n| (0.0, 1.0 / n as f32)).collect();
        let cents = |stretch: f64, hz: f64| 1200.0 * heard(&std::array::from_fn(|i| stretch * (i as f64 + 1.0).log2()), &saw, hz);
        assert_eq!(cents(0.0, 110.0), 0.0);
        assert!((20.0..50.0).contains(&cents(0.018, 110.0)), "{}", cents(0.018, 110.0));
        assert!((50.0..100.0).contains(&cents(0.04, 110.0)), "{}", cents(0.04, 110.0));
        assert!(cents(0.3, 110.0) < 1.0, "{}", cents(0.3, 110.0));
    }
}
