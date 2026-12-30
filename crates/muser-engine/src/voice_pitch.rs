//! 改一条人声（单音）的音高而不改它的音色：按周期切段、重新摆开（TD-PSOLA）。修音（`pitch_correct`）和
//! 保持共振峰的移调（`pitch_shift` 的 `keep_formants`）共用。
//!
//! 声带每响一下，声道就"嗡"一声；音高是这些"嗡"隔多久来一次，音色（共振峰）是每一声"嗡"自己的样子。所以把声音切成
//! 一个周期一段（两边渐隐，长两个周期），段的样子不动、只改段和段的间隔，音高变了，嗓子还是那副嗓子。
//! 反过来，把每一段自己拉长压短，就只动共振峰。
//!
//! 切在哪：每一段在"上一段加整数个周期"的附近，挪到和上一段最像的地方，相邻的段就对得齐。
//! 辅音、气声不分周期，照原来的时间放（共振峰照样改）；声带在响、只是认不准音高的地方，照前后的音高移——原样放出去，
//! 说话的时候就会漏出原来那个人（量过：说话里五分之一的浊音认不准）。
//! 高处的气声不跟着段走：升高的时候同一段要放两遍，沙沙声放两遍就成了蜂鸣，所以每次错开一点取。
//!要往后看几十毫秒，这段延迟报给渲染，由它补齐。

use std::collections::VecDeque;
use std::f64::consts::PI;

use manguebyte::prelude::{AudioBuffer, ProcessContext, ProcessSpec, Processor};

use crate::pedals::{lanczos, pitch_in, Pedal};

/// 最低认到这个音高（和 [`pitch_of`] 一样）。
const LOWEST_HZ: f64 = 70.0;
/// 每隔多久听一次音高（秒）；听多长的一段（秒）。
const HOP: f64 = 0.005;
const WINDOW: f64 = 0.043;
/// 段的中心每段最多往声带那一下挪几个周期；找那一下时看前后几个周期的能量。
/// 每段靠过去差的几分之几：一步到位会来回抖，音高跟着抖几个音分。
const EASE: f64 = 0.01;
const PULL: f64 = 0.004;
const WIDE: f64 = 0.4;
/// 认不出音高的地方一段多长（秒）。
const PLAIN: f64 = 0.005;

/// 音阶：从主音数起，哪几个半音在里面。
fn scale_mask(scale: &str) -> [bool; 12] {
    let on: &[usize] = match scale.trim().to_ascii_lowercase().as_str() {
        "major" => &[0, 2, 4, 5, 7, 9, 11],
        "minor" => &[0, 2, 3, 5, 7, 8, 10],
        "harmonic_minor" => &[0, 2, 3, 5, 7, 8, 11],
        "major_pentatonic" => &[0, 2, 4, 7, 9],
        "minor_pentatonic" => &[0, 3, 5, 7, 10],
        _ => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    };
    std::array::from_fn(|i| on.contains(&i))
}

/// 要把音高改到哪。
enum Aim {
    /// 整个移这么多半音；共振峰留住多少（0 跟着走，1 不动）
    Shift { semitones: f64, cents: f64, keep: f64 },
    /// 拉到音阶里最近的音（或者带路的那条轨正在响的音）
    Tune { notes: [bool; 12], speed_ms: f64, strength: f64, formant: f64, now: Option<f64>, pull: f64, quiet: f64 },
}

/// 二阶低通（Butterworth）。
#[derive(Clone, Copy, Default)]
struct Low {
    b: f64,
    a: [f64; 2],
    z: [f64; 2],
}

impl Low {
    fn new(hz: f64, sr: f64) -> Self {
        let w = 2.0 * PI * hz / sr;
        let (cos, alpha) = (w.cos(), w.sin() / std::f64::consts::SQRT_2);
        Self { b: (1.0 - cos) / 2.0 / (1.0 + alpha), a: [-2.0 * cos / (1.0 + alpha), (1.0 - alpha) / (1.0 + alpha)], z: [0.0; 2] }
    }
    fn next(&mut self, x: f32) -> f32 {
        let x = f64::from(x) * self.b;
        let y = x + self.z[0];
        self.z = [2.0 * x - self.a[0] * y + self.z[1], x - self.a[1] * y];
        y as f32
    }
}

/// 这一刻听到了什么。
#[derive(Clone, Copy, PartialEq)]
enum Sound {
    /// 有音高（MIDI 半音）
    Note(f64),
    /// 声带在响，可是认不准音高（滑得快、沙哑、刚开口）
    Rough,
    /// 辅音、气声、静音
    Breath,
}

/// 听音高：最近的一段声音，只留低处（四分之一采样率）——说话里的气声会把高处搅乱，低处还是整齐的。
#[derive(Default)]
struct Ear {
    low: Low,
    ring: Vec<f32>,
    /// 同一刻全部的能量
    all: Vec<f32>,
    at: usize,
    sum: f32,
    count: usize,
    last: Option<f64>,
}

impl Ear {
    fn new(sr: f64) -> Self {
        let n = (WINDOW * sr / 4.0) as usize;
        Self { low: Low::new(900.0, sr), ring: vec![0.0; n], all: vec![0.0; n], ..Default::default() }
    }
    fn push(&mut self, x: f32) {
        let y = self.low.next(x);
        self.sum += x * x;
        self.count += 1;
        if self.count.is_multiple_of(4) {
            self.ring[self.at] = y;
            self.all[self.at] = self.sum / 4.0;
            self.at = (self.at + 1) % self.ring.len();
            self.sum = 0.0;
        }
    }
    fn hear(&mut self, sr: f64) -> Sound {
        let n = self.ring.len();
        let x: Vec<f32> = (0..n).map(|i| self.ring[(self.at + i) % n]).collect();
        // 正中间那一半：音高变得快、刚开口的时候，整段对不齐，短的才对得上
        let mid = &x[n / 4..n - n / 4];
        let all: f32 = (n / 4..n - n / 4).map(|i| self.all[(self.at + i) % n]).sum();
        let share = mid.iter().map(|v| v * v).sum::<f32>() / all.max(1e-9);
        let note = |p: (f64, f32)| (69.0 + 12.0 * (p.0 / 440.0).log2(), p.1);
        let (long, short) = (pitch_in(&x, sr / 4.0).map(note), pitch_in(mid, sr / 4.0).map(note));
        let near = |p: &(f64, f32)| self.last.is_some_and(|l| (l - p.0).abs() < 2.0);
        let found = long
            .filter(|p| p.1 >= 0.7)
            .or(short.filter(|p| p.1 >= 0.85 || (p.1 >= 0.6 && near(p))))
            .or(long.filter(|p| p.1 >= 0.6 || (p.1 >= 0.4 && near(p))))
            .filter(|_| share > 0.05);
        self.last = found.map(|p| p.0);
        match found {
            Some(p) => Sound::Note(p.0),
            None if share > 0.2 && all > 1e-7 * n as f32 => Sound::Rough,
            None => Sound::Breath,
        }
    }
}

/// 某一刻：第几个采样、原来的音高、改成多高（半音）。
#[derive(Clone, Copy)]
struct Heard {
    at: f64,
    from: f64,
    to: f64,
}

pub struct VoicePitch {
    aim: Aim,
    mix: f64,
    sr: f64,
    /// 最近的输入：各声道，最后一条是单声道的和
    past: Vec<Vec<f32>>,
    /// 正在拼的输出（各声道）
    made: Vec<Vec<f32>>,
    n: i64,
    ear: Ear,
    guide: Ear,
    /// 听到的头几次（取中位数，去掉偶尔认错的八度），然后是定下来的
    raw: [Sound; 3],
    heard: VecDeque<Option<Heard>>,
    heard_at: f64,
    /// 下一段放在哪、上一段放在哪、上一段取自哪
    next: f64,
    last: f64,
    mark: Option<f64>,
    /// 高处（4 kHz 以上，各声道，最后一条是单声道的和）、分它出来的滤波器、错开多少用的随机数
    high: Vec<Vec<f32>>,
    split: Vec<Low>,
    dice: u32,
    /// 最近认准的音高：认不准的时候用它
    known: Option<f64>,
}

impl VoicePitch {
    fn new(aim: Aim, mix: f64) -> Self {
        Self {
            aim,
            mix,
            sr: 48_000.0,
            past: Vec::new(),
            made: Vec::new(),
            n: 0,
            ear: Ear::default(),
            guide: Ear::default(),
            raw: [Sound::Breath; 3],
            heard: VecDeque::new(),
            heard_at: 0.0,
            next: 0.0,
            last: 0.0,
            mark: None,
            high: Vec::new(),
            split: Vec::new(),
            dice: 1,
            known: None,
        }
    }

    pub fn shift(semitones: f64, cents: f64, keep: f64, mix: f64) -> Self {
        Self::new(Aim::Shift { semitones, cents, keep }, mix)
    }

    /// `key`、`scale` 已经校验过。
    pub fn tune(key: &str, scale: &str, speed_ms: f64, strength: f64, formant: f64, mix: f64) -> Self {
        let (mask, root) = (scale_mask(scale), usize::from(muser_core::tuning::pitch_class(key).unwrap_or(0)));
        let notes = std::array::from_fn(|pc| mask[(pc + 12 - root) % 12]);
        Self::new(Aim::Tune { notes, speed_ms, strength, formant, now: None, pull: 0.0, quiet: 0.0 }, mix)
    }

    /// 段自己压短多少（>1 共振峰往上）。
    fn squeeze(&self, moved: f64) -> f64 {
        let st = match self.aim {
            Aim::Shift { keep, .. } => moved * (1.0 - keep),
            Aim::Tune { formant, .. } => formant,
        };
        2f64.powf(st / 12.0).clamp(0.5, 2.0)
    }

    /// 听一次音高，定下这一刻要改到哪。
    fn listen(&mut self) {
        self.raw.rotate_left(1);
        self.raw[2] = self.ear.hear(self.sr);
        // 中间那一次的：三次里的中位数
        let or = |s: Sound, p: f64| if let Sound::Note(n) = s { n } else { p };
        let from = match self.raw[1] {
            Sound::Note(p) => {
                let mut near = [or(self.raw[0], p), p, or(self.raw[2], p)];
                near.sort_by(f64::total_cmp);
                self.known = Some(near[1]);
                self.known
            }
            // 认不准：接下来那一次认出来了就用它，不然用刚才的
            Sound::Rough => {
                if let Sound::Note(n) = self.raw[2] {
                    self.known = Some(n);
                }
                Some(self.known.unwrap_or(48.0))
            }
            Sound::Breath => None,
        };
        let guide = matches!(self.aim, Aim::Tune { .. }).then(|| self.guide.hear(self.sr)).and_then(|s| if let Sound::Note(n) = s { Some(n) } else { None });
        let to = match (&mut self.aim, from) {
            (Aim::Shift { semitones, cents, .. }, p) => p.map(|p| p + *semitones + *cents / 100.0),
            (Aim::Tune { now, pull, quiet, .. }, None) => {
                // 停够久了：下一句从头来
                *quiet += HOP;
                if *quiet > 0.05 {
                    (*now, *pull) = (None, 0.0);
                }
                None
            }
            // 认不准的时候不挑新的音，照刚才拉了多少接着拉
            (Aim::Tune { strength, pull, .. }, Some(p)) if self.raw[1] == Sound::Rough => Some(p + *pull * *strength),
            (Aim::Tune { notes, speed_ms, strength, now, pull, quiet, .. }, Some(p)) => {
                *quiet = 0.0;
                let want = match guide {
                    // 带路的那条轨在响：它的音，挪到离歌手最近的八度
                    Some(g) => g.round() + 12.0 * ((p - g) / 12.0).round(),
                    None => {
                        let near = (-12..=12)
                            .map(|d| p.round() + f64::from(d))
                            .filter(|m| notes[(*m as i64).rem_euclid(12) as usize])
                            .min_by(|a, b| (a - p).abs().total_cmp(&(b - p).abs()))
                            .unwrap_or(p.round());
                        // 在两个音中间晃：没有明显离另一个更近就不换
                        match *now {
                            Some(m) if (m - p).abs() < (near - p).abs() + 0.2 && (m - p).abs() < 1.5 => m,
                            _ => near,
                        }
                    }
                };
                *now = Some(want);
                let k = if *speed_ms <= 0.0 { 1.0 } else { 1.0 - (-HOP * 1000.0 / *speed_ms).exp() };
                *pull += k * (want - p - *pull);
                Some(p + *pull * *strength)
            }
        };
        self.heard_at = self.n as f64 - (WINDOW / 2.0 + HOP) * self.sr;
        self.heard.push_back(from.zip(to).map(|(from, to)| Heard { at: self.heard_at, from, to }));
        if self.heard.len() > 64 {
            self.heard.pop_front();
        }
    }

    /// 某一刻原来的音高、改成的音高（半音）；没有音高是 None。
    fn pitch_at(&self, t: f64) -> Option<(f64, f64)> {
        let back = ((self.heard_at - t) / (HOP * self.sr)).max(0.0);
        let k = back as usize;
        let get = |k: usize| self.heard.len().checked_sub(1 + k).and_then(|i| self.heard[i]);
        match (get(k), get(k + 1)) {
            (Some(b), Some(a)) if (a.from - b.from).abs() < 3.0 => {
                let f = ((t - a.at) / (b.at - a.at).max(1.0)).clamp(0.0, 1.0);
                Some((a.from + (b.from - a.from) * f, a.to + (b.to - a.to) * f))
            }
            (Some(b), _) if back.fract() < 0.5 => Some((b.from, b.to)),
            (_, Some(a)) if back.fract() >= 0.5 => Some((a.from, a.to)),
            _ => None,
        }
    }

    fn mono(&self, i: i64) -> f32 {
        let ring = self.past.last().expect("prepared");
        ring[i.rem_euclid(ring.len() as i64) as usize]
    }

    /// 这一段取自哪（采样，可以不是整数）：离 `at` 不远、和上一段对得上的地方。
    fn cut(&self, at: f64, period: f64) -> f64 {
        let half = (period / 2.0) as i64;
        let Some(prev) = self.mark else {
            return self.thump(at - period / 2.0, period);
        };
        let steps = ((at - period / 2.0 - prev) / period).round();
        if steps < 1.0 {
            return prev;
        }
        let (guess, from) = ((prev + steps * period).round() as i64, prev.round() as i64);
        let reach = (period * 0.12).ceil() as i64 + 1;
        let like = |c: i64| {
            let (mut ab, mut aa, mut bb) = (0f32, 1e-9f32, 1e-9f32);
            for d in -half..=half {
                let (a, b) = (self.mono(from + d), self.mono(c + d));
                (ab, aa, bb) = (ab + a * b, aa + a * a, bb + b * b);
            }
            f64::from(ab / (aa * bb).sqrt())
        };
        let scores: Vec<f64> = (-reach..=reach).map(|d| like(guess + d)).collect();
        let k = (1..scores.len() - 1).max_by(|a, b| scores[*a].total_cmp(&scores[*b])).unwrap_or(reach as usize);
        let (a, b, c) = (scores[k - 1], scores[k], scores[k + 1]);
        let bend = a - 2.0 * b + c;
        let fine = if bend < -1e-9 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
        // 上一段是从小数的位置取的：零头也带过来
        let mark = guess as f64 + (k as i64 - reach) as f64 + fine + (prev - from as f64);
        // 元音变了，最响的那一下会挪：慢慢跟过去（一段挪千分之几个周期，听不出音高动）
        // 修音只挪一点点，段本来就接得上，不用跟（跟了会偏几个音分）
        if matches!(self.aim, Aim::Tune { .. }) {
            return mark;
        }
        let most = period * PULL;
        mark + (EASE * (self.thump(mark, period) - mark)).clamp(-most, most)
    }

    /// `around` 前后半个周期里声带"嗡"的那一下在哪：能量最集中的地方。段以它为中心，各次谐波在段的中间是同相的，
    /// 换了间隔加起来才不会互相抵消。
    fn thump(&self, around: f64, period: f64) -> f64 {
        let (half, wide) = ((period / 2.0) as i64, (period * WIDE).max(1.0) as i64);
        let weight: Vec<f32> = (-wide..=wide).map(|d| 0.5 + 0.5 * (PI * d as f64 / (wide + 1) as f64).cos() as f32).collect();
        let energy = |c: i64| -> f32 { weight.iter().enumerate().map(|(i, w)| w * self.mono(c - wide + i as i64).powi(2)).sum() };
        let mid = around.round() as i64;
        (mid - half..=mid + half).max_by(|a, b| energy(*a).total_cmp(&energy(*b))).unwrap_or(mid) as f64
    }

    /// 高处隔一个周期像不像（0 是气声，1 是整齐的泛音）。
    fn evenness(&self, at: f64, period: f64) -> f64 {
        let line = self.high.last().expect("prepared");
        let get = |i: i64| line[i.rem_euclid(line.len() as i64) as usize];
        let (at, half) = (at.round() as i64, (period / 2.0) as i64);
        // 高处的波很短，周期差半个采样就对不上：前后几个采样都试
        let best = (-3..=3)
            .map(|k| {
                let lag = period.round() as i64 + k;
                let (mut ab, mut aa, mut bb) = (0f32, 1e-12f32, 1e-12f32);
                for d in -half..=half {
                    let (a, b) = (get(at + d), get(at + d - lag));
                    (ab, aa, bb) = (ab + a * b, aa + a * a, bb + b * b);
                }
                ab / (aa * bb).sqrt()
            })
            .fold(0f32, f32::max);
        ((f64::from(best) - 0.3) / 0.5).clamp(0.0, 1.0)
    }

    /// 把一段加进输出。`air`：高处有多整齐、不整齐的那部分错开多少取；`fade`：两边渐隐多长；`from`：取自哪；`rate`：读多快。
    fn lay(&mut self, at: f64, from: f64, (left, right): (f64, f64), (rate, gain): (f64, f64), air: Option<(f64, f64)>, tau: i64) {
        let (a, b) = (((at - left).ceil() as i64).max(tau), (at + right).floor() as i64);
        let channels = self.made.len();
        let (size, out) = (self.past[0].len() as i64, self.made[0].len() as i64);
        for t in a..=b {
            let d = t as f64 - at;
            let w = 0.5 + 0.5 * (PI * (d / if d < 0.0 { left } else { right }).clamp(-1.0, 1.0)).cos();
            let pos = from + d * rate;
            let (whole, frac) = (pos.floor(), pos - pos.floor());
            let kernel = lanczos(frac);
            let first = whole as i64 - 3;
            let read =
                |line: &[f32], first: i64| -> f32 { kernel.iter().enumerate().map(|(i, k)| k * line[(first + i as i64).rem_euclid(size) as usize]).sum() };
            for c in 0..channels {
                let mut v = read(&self.past[c], first);
                if let Some((even, off)) = air.filter(|a| a.0 < 0.999) {
                    let other = read(&self.high[c], first + off as i64);
                    v += (even - 1.0) as f32 * read(&self.high[c], first) + (1.0 - even * even).sqrt() as f32 * other;
                }
                self.made[c][t.rem_euclid(out) as usize] += v * (w * gain) as f32;
            }
        }
    }

    /// 输出走到 `tau` 了：该放的段都放上。
    fn build(&mut self, tau: i64) {
        loop {
            let c = self.next;
            let (period, gap, rate) = match self.pitch_at(c) {
                Some((from, to)) => {
                    let len = |st: f64| self.sr / (440.0 * 2f64.powf((st - 69.0) / 12.0));
                    (Some(len(from)), len(to), self.squeeze(to - from))
                }
                None => {
                    let moved = if let Aim::Shift { semitones, cents, .. } = self.aim { semitones + cents / 100.0 } else { 0.0 };
                    (None, (PLAIN * self.sr).round(), self.squeeze(moved))
                }
            };
            let half = period.unwrap_or(gap) / rate;
            if c - half.max(gap) - 1.0 > tau as f64 {
                return;
            }
            match period {
                Some(p) => {
                    let from = self.cut(c, p);
                    self.mark = Some(from);
                    // 段摆得密（稀）了，响度补回来；段自己压短了也是
                    // 高处有多像周期的：越不像，越要错开取；没怎么移就不用
                    let even = self.evenness(from, p);
                    let moved = (12.0 * (p / gap).log2().abs()).min(1.0);
                    self.dice = self.dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let off = (f64::from(self.dice >> 8) / 16_777_216.0 - 0.5) * p;
                    self.lay(c, from, (half, half), (rate, (gap / p * rate).sqrt()), Some((1.0 - (1.0 - even) * moved, off)), tau);
                }
                None => {
                    self.mark = None;
                    // 原样放：两边渐隐正好接上，加起来是 1
                    let c = c.round();
                    self.lay(c, c, ((c - self.last).max(1.0), gap), (rate, 1.0), None, tau);
                    self.next = c;
                }
            }
            self.last = self.next;
            self.next += gap;
        }
    }

    fn run(&mut self, buffer: &mut AudioBuffer<f32>, context: Option<&ProcessContext<'_, f32>>) {
        let channels = buffer.num_channels().min(self.made.len());
        if channels == 0 {
            return;
        }
        let key = context.and_then(|c| c.sidechain.filter(|s| s.num_channels() > 0).map(|s| (s, c.offset)));
        let (hop, latency) = ((HOP * self.sr) as i64, self.latency_samples() as i64);
        let (size, out) = (self.past[0].len() as i64, self.made[0].len() as i64);
        let mix = self.mix as f32;
        for i in 0..buffer.num_frames() {
            let at = (self.n % size) as usize;
            let mut sum = 0.0;
            let mut high = 0.0;
            for c in 0..channels {
                let x = buffer.channel(c)[i];
                self.high[c][at] = x - self.split[c].next(x);
                high += self.high[c][at] / channels as f32;
                self.past[c][at] = x;
                sum += x / channels as f32;
            }
            self.past.last_mut().expect("prepared")[at] = sum;
            self.high.last_mut().expect("prepared")[at] = high;
            self.ear.push(sum);
            if let Some((s, offset)) = key {
                let k = offset + i;
                self.guide.push(if k < s.num_frames() { (0..s.num_channels()).map(|c| s.channel(c)[k]).sum::<f32>() } else { 0.0 });
            }
            self.n += 1;
            if self.n % hop == 0 {
                self.listen();
            }
            let tau = self.n - 1 - latency;
            if tau >= 0 {
                self.build(tau);
            }
            for c in 0..channels {
                let k = tau.rem_euclid(out) as usize;
                let wet = std::mem::take(&mut self.made[c][k]);
                let dry = if tau >= 0 { self.past[c][(tau % size) as usize] } else { 0.0 };
                buffer.channel_mut(c)[i] = dry * (1.0 - mix) + wet * mix;
            }
        }
    }
}

impl Processor<f32> for VoicePitch {
    fn prepare(&mut self, spec: &ProcessSpec) {
        self.sr = spec.sample_rate;
        let channels = spec.num_channels.max(1);
        self.past = vec![vec![0.0; (0.25 * self.sr) as usize]; channels + 1];
        self.high = self.past.clone();
        self.made = vec![vec![0.0; (0.25 * self.sr) as usize]; channels];
        self.reset();
    }
    fn process(&mut self, buffer: &mut AudioBuffer<f32>) {
        self.run(buffer, None);
    }
    fn process_with(&mut self, buffer: &mut AudioBuffer<f32>, context: &ProcessContext<'_, f32>) {
        self.run(buffer, Some(context));
    }
    fn reset(&mut self) {
        self.past.iter_mut().chain(&mut self.made).chain(&mut self.high).for_each(|l| l.fill(0.0));
        (self.ear, self.guide) = (Ear::new(self.sr), Ear::new(self.sr));
        (self.n, self.raw, self.heard_at, self.next, self.last, self.mark) = (0, [Sound::Breath; 3], 0.0, 0.0, 0.0, None);
        self.split = vec![Low::new(4000.0, self.sr); self.made.len()];
        (self.dice, self.known) = (1, None);
        self.heard.clear();
        if let Aim::Tune { now, pull, quiet, .. } = &mut self.aim {
            (*now, *pull, *quiet) = (None, 0.0, 0.0);
        }
    }
    /// 最低的音里：段压到一半长时要两个周期，取段再往后看一个多周期。
    fn latency_samples(&self) -> usize {
        (3.2 * self.sr / LOWEST_HZ) as usize
    }
}

impl Pedal for VoicePitch {
    fn set(&mut self, name: &str, v: f64) {
        if name == "mix" {
            self.mix = v;
        }
        match &mut self.aim {
            Aim::Shift { semitones, cents, keep } => match name {
                "semitones" => *semitones = v,
                "cents" => *cents = v,
                "keep_formants" => *keep = v,
                _ => {}
            },
            Aim::Tune { speed_ms, strength, formant, .. } => match name {
                "speed_ms" => *speed_ms = v,
                "strength" => *strength = v,
                "formant_shift" => *formant = v,
                _ => {}
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pedals::pitch_of;

    const SR: f64 = 48_000.0;

    /// 一副假嗓子：脉冲过两个共振峰（700、1200 Hz），音高按 `hz(秒)` 走。
    fn sing(seconds: f64, mut hz: impl FnMut(f64) -> f64) -> Vec<f32> {
        let mut phase = 0.0;
        let mut ring = [[0f64; 2]; 2];
        (0..(seconds * SR) as usize)
            .map(|i| {
                phase += hz(i as f64 / SR) / SR;
                let mut x = 0.0;
                if phase >= 1.0 {
                    phase -= 1.0;
                    x = 1.0;
                }
                let mut y = 0.0;
                for (f, r) in [700.0, 1200.0].iter().zip(&mut ring) {
                    let q = (-PI * 110.0 / SR).exp();
                    let v = x + 2.0 * q * (2.0 * PI * f / SR).cos() * r[0] - q * q * r[1];
                    (r[1], r[0]) = (r[0], v);
                    y += v * 0.02;
                }
                y as f32
            })
            .collect()
    }

    fn through(mut fx: VoicePitch, x: &[f32], guide: Option<&[f32]>) -> Vec<f32> {
        fx.prepare(&ProcessSpec { sample_rate: SR, max_block_size: 480, num_channels: 1 });
        let lat = fx.latency_samples();
        let mut y = Vec::new();
        let padded: Vec<f32> = x.iter().copied().chain(std::iter::repeat_n(0.0, lat)).collect();
        for (n, part) in padded.chunks(480).enumerate() {
            let mut b = AudioBuffer::new(1, part.len());
            b.channel_mut(0).copy_from_slice(part);
            match guide {
                Some(g) => {
                    let mut s = AudioBuffer::new(1, part.len());
                    for (k, v) in s.channel_mut(0).iter_mut().enumerate() {
                        *v = g.get(n * 480 + k).copied().unwrap_or(0.0);
                    }
                    let (events, transport) = (manguebyte::prelude::EventBuffer::new(), manguebyte::prelude::Transport::STOPPED);
                    fx.process_with(&mut b, &ProcessContext::new(&events, &transport).with_sidechain(&s));
                }
                None => fx.process(&mut b),
            }
            y.extend_from_slice(b.channel(0));
        }
        y.split_off(lat)
    }

    /// 每 20 毫秒的音高（半音），掐掉头尾。
    fn pitches(y: &[f32]) -> Vec<f64> {
        let w = (WINDOW * SR) as usize;
        let mid = &y[(0.2 * SR) as usize..y.len() - (0.1 * SR) as usize];
        mid.windows(w).step_by(960).filter_map(|s| pitch_of(s, 0, SR)).map(|hz| 69.0 + 12.0 * (hz / 440.0).log2()).collect()
    }
    fn level(y: &[f32], hz: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in y.iter().enumerate() {
            let (s, c) = (2.0 * PI * hz * i as f64 / SR).sin_cos();
            let w = 0.5 - 0.5 * (2.0 * PI * i as f64 / y.len() as f64).cos();
            (re, im) = (re + f64::from(*v) * c * w, im + f64::from(*v) * s * w);
        }
        20.0 * (re.hypot(im) / y.len() as f64).log10()
    }

    #[test]
    fn a_wavering_voice_is_pulled_onto_the_note() {
        // A3 高了 30 音分，还带着 ±40 音分的颤音
        let hz = |t: f64| 220.0 * 2f64.powf((0.3 + 0.4 * (2.0 * PI * 5.5 * t).sin()) / 12.0);
        let x = sing(1.5, hz);
        let hard = pitches(&through(VoicePitch::tune("A", "minor", 0.0, 1.0, 0.0, 1.0), &x, None));
        assert!(hard.len() > 40 && hard.iter().all(|p| (p - 57.0).abs() < 0.06), "{hard:?}");
        // 慢慢拉：平均准了，颤音还在
        let soft = pitches(&through(VoicePitch::tune("A", "minor", 200.0, 1.0, 0.0, 1.0), &x, None));
        let (mean, wide) =
            (soft.iter().sum::<f64>() / soft.len() as f64, soft.iter().cloned().fold(f64::MIN, f64::max) - soft.iter().cloned().fold(f64::MAX, f64::min));
        assert!((mean - 57.0).abs() < 0.12 && wide > 0.4, "{mean} {wide}");
        // 音阶里没有的音不去；力度减半只拉一半
        let sharp = sing(1.0, |_| 233.08 * 2f64.powf(-0.1 / 12.0));
        let y = pitches(&through(VoicePitch::tune("C", "major", 0.0, 1.0, 0.0, 1.0), &sharp, None));
        assert!(y.iter().all(|p| (p - 57.0).abs() < 0.06), "B flat goes to A in C major: {y:?}");
        // 低男声、女高音
        for (hz, note) in [(84.0, 40.0), (890.0, 81.0)] {
            let y = pitches(&through(VoicePitch::tune("C", "chromatic", 0.0, 1.0, 0.0, 1.0), &sing(1.0, |_| hz), None));
            assert!(y.len() > 20 && y.iter().all(|p| (p - note).abs() < 0.1), "{hz}: {y:?}");
        }
    }

    #[test]
    fn a_guide_track_says_which_note() {
        let x = sing(1.0, |_| 220.0);
        // 带路的在 C5：歌手被拉到最近的 C（C4，往上三个半音）
        let guide = sing(1.0, |_| 523.25);
        let y = pitches(&through(VoicePitch::tune("C", "chromatic", 0.0, 1.0, 0.0, 1.0), &x, Some(&guide)));
        assert!(y.len() > 20 && y.iter().all(|p| (p - 60.0).abs() < 0.06), "{y:?}");
    }

    #[test]
    fn a_shift_keeps_the_vowel_and_the_level() {
        let x = sing(1.2, |_| 150.0);
        let y = through(VoicePitch::shift(7.0, 0.0, 1.0, 1.0), &x, None);
        let p = pitches(&y);
        let want = 69.0 + 12.0 * (150f64 / 440.0).log2() + 7.0;
        assert!(p.iter().all(|p| (p - want).abs() < 0.06), "{p:?} {want}");
        let mid = |v: &[f32]| v[14_400..43_200].to_vec();
        let (x, y) = (mid(&x), mid(&y));
        // 150 Hz 升五度是 224.7：第三次泛音 674 在共振峰上，第九次 2022 在外面。共振峰跟着走的话最响的会在 1050 附近
        let f = 440.0 * 2f64.powf((want - 69.0) / 12.0);
        assert!(level(&y, 3.0 * f) > level(&y, 4.0 * f) + 3.0 && level(&y, 3.0 * f) > level(&y, 9.0 * f) + 12.0);
        let rms = |v: &[f32]| 10.0 * (v.iter().map(|a| f64::from(a * a)).sum::<f64>() / v.len() as f64).log10();
        assert!((rms(&x) - rms(&y)).abs() < 2.0, "{} {}", rms(&x), rms(&y));
    }

    /// 沙哑的、一开口就在滑的声音认不准音高，也不能把原来的声音原样放出去。
    #[test]
    fn a_rough_voice_does_not_leak_through() {
        // 每 7 毫秒音高乱跳一次（一个八度里）
        let x = sing(1.5, |t| {
            let n = (t / 0.007) as u32;
            90.0 * 2f64.powf(f64::from(n.wrapping_mul(2_654_435_761) >> 8) / 16_777_216.0)
        });
        // 嗓子全留：漏出来的话就和原来一模一样
        let y = through(VoicePitch::shift(10.0, 0.0, 1.0, 1.0), &x, None);
        let same = |i: usize| {
            let (a, b) = (&x[i..i + 960], &y[i..i + 960]);
            let dot = |p: &[f32], q: &[f32]| p.iter().zip(q).map(|(p, q)| p * q).sum::<f32>();
            dot(a, b) / (dot(a, a) * dot(b, b)).sqrt().max(1e-9)
        };
        let leaks = (9_600..67_000).step_by(480).filter(|i| same(*i) > 0.95).count();
        assert!(leaks < 4, "{leaks} of 120 pieces are the original");
    }

    #[test]
    fn what_has_no_pitch_passes_through_untouched() {
        let mut seed = 1u32;
        let x: Vec<f32> = (0..24_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / 8_388_608.0 - 1.0
            })
            .collect();
        let y = through(VoicePitch::shift(5.0, 0.0, 1.0, 1.0), &x, None);
        let off = (2000..22_000).map(|i| (x[i] - y[i]).abs()).fold(0.0, f32::max);
        assert!(off < 1e-3, "{off}");
    }
}
