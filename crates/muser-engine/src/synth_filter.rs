//! 波表合成器的滤波器：干净的（状态变量）和有脾气的（梯形、二极管、MS-20、梳状、元音）。
//!
//! 有脾气的那几种都会自己削：共振的反馈一大，滤波器里面就饱和，声音变厚、变毛；共振拧到头自己会响（`diode` 不会，303 也不会）。
//! 每个音、每个滤波器一份 [`Cell`]；一小段算一次系数（[`Coef`]），截止还可以被振荡器一个样本一个样本地推（`fm`）。

use std::f64::consts::PI;

pub const FILTERS: &[&str] =
    &["off", "lp12", "lp24", "hp12", "hp24", "bp12", "notch", "ladder", "ladder12", "diode", "ms20", "ms20hp", "comb", "comb-", "vowel"];
/// 从这一个开始是会自己饱和的。
const LADDER: usize = 7;
/// 有脾气的滤波器里面，信号多大开始弯：越小越干净。
const HEAT: f64 = 0.6;
/// 五个元音（a e i o u），各四个共振峰：Hz、dB。
const VOWELS: [[(f64, f64); 4]; 5] = [
    [(650.0, 0.0), (1080.0, -4.0), (2650.0, -7.0), (3300.0, -10.0)],
    [(400.0, 0.0), (1700.0, -9.0), (2600.0, -9.0), (3300.0, -12.0)],
    [(290.0, 0.0), (1870.0, -11.0), (2800.0, -13.0), (3400.0, -15.0)],
    [(400.0, 0.0), (800.0, -5.0), (2600.0, -12.0), (3200.0, -14.0)],
    [(350.0, 0.0), (600.0, -9.0), (2700.0, -17.0), (3300.0, -20.0)],
];

/// 零延迟的状态变量滤波器（一节 12 dB）。
#[derive(Clone, Copy, Default)]
pub(crate) struct Svf {
    s1: f64,
    s2: f64,
}

impl Svf {
    /// 返回（低通、带通、高通）。g = tan(π·fc/fs)，k = 1/Q。
    #[inline]
    pub(crate) fn tick(&mut self, x: f64, g: f64, k: f64) -> (f64, f64, f64) {
        let hp = (x - (k + g) * self.s1 - self.s2) / (1.0 + g * (g + k));
        let bp = g * hp + self.s1;
        let lp = g * bp + self.s2;
        self.s1 = g * hp + bp;
        self.s2 = g * bp + lp;
        (lp, bp, hp)
    }
}

/// 这一小段的系数。
#[derive(Clone, Copy, Default)]
pub struct Coef {
    model: usize,
    drive: f64,
    hz: f64,
    res: f64,
    g: f64,
    k: f64,
    /// 梳状：绕一圈多少个样本、绕回来剩多少、高处每圈磨掉多少。
    round: f64,
    keep: f64,
    dull: f64,
    vowel: [(f64, f64, f64); 4],
}

impl Coef {
    /// `morph`：元音走到哪（0 a … 1 u）；梳状的高处磨掉多少。
    pub fn new(model: usize, cutoff: f64, resonance: f64, morph: f64, drive_db: f64, sr: f64) -> Self {
        let clean = model < LADDER;
        let hz = cutoff.clamp(20.0, sr * 0.45);
        let g = (PI * hz / sr).tan();
        let res = resonance.clamp(0.0, if clean { 0.98 } else { 1.0 });
        let mut c = Self { model, drive: 10f64.powf(drive_db / 20.0), hz, res, g, ..Self::default() };
        match FILTERS[model] {
            "ladder" | "ladder12" => c.k = 4.1 * res,
            // 二极管一节节互相牵着：转半圈的地方在一节的截止的 1.195 倍，那里要 18.4 倍的反馈才自己响
            "diode" => (c.g, c.k) = ((PI * (hz / 1.195).min(sr * 0.45) / sr).tan(), 18.1 * res),
            "ms20" | "ms20hp" => c.k = 2.1 * res,
            "comb" | "comb-" => {
                c.dull = 0.92 * morph.clamp(0.0, 1.0);
                // 磨高处的那个低通自己也拖一点时间：扣掉，不然音偏低
                let period = if FILTERS[model] == "comb" { sr / hz } else { sr / hz / 2.0 };
                c.round = (period - c.dull / (1.0 - c.dull)).max(2.0);
                c.keep = 0.998 * (1.0 - 0.7 * (1.0 - res).powi(2));
            }
            "vowel" => {
                let at = morph.clamp(0.0, 1.0) * (VOWELS.len() - 1) as f64;
                let (i, x) = ((at as usize).min(VOWELS.len() - 2), at - (at as usize).min(VOWELS.len() - 2) as f64);
                for (o, (a, b)) in c.vowel.iter_mut().zip(VOWELS[i].iter().zip(&VOWELS[i + 1])) {
                    let f = (a.0.ln() * (1.0 - x) + b.0.ln() * x).exp();
                    let wide = 160.0 * (1.0 - 0.8 * res) * (1.0 + f / 4000.0);
                    let g = (PI * (f * hz / 1000.0).clamp(20.0, sr * 0.45) / sr).tan();
                    *o = (g, wide / f, 10f64.powf((a.1 * (1.0 - x) + b.1 * x) / 20.0));
                }
            }
            _ => c.k = 2.0 * (1.0 - res).powf(1.6).max(0.02),
        }
        c
    }

    /// 给编辑页画曲线用：现在的截止（Hz）和共振。
    pub fn shown(&self) -> (f64, f64) {
        (self.hz, self.res)
    }
}

/// 一个声道的一个滤波器的记忆。
#[derive(Clone, Default)]
pub struct Cell {
    svf: [Svf; 4],
    s: [f64; 4],
    line: Vec<f64>,
    at: usize,
    round: f64,
    worn: f64,
}

impl Cell {
    pub fn clear(&mut self) {
        (self.svf, self.s, self.round, self.worn) = Default::default();
        self.line.fill(0.0);
    }

    /// 一个样本。`push`：这一刻把截止推高几个八度。
    #[inline]
    pub fn tick(&mut self, c: &Coef, x: f64, push: f64) -> f64 {
        let g = if push == 0.0 { c.g } else { (c.g * push.exp2()).clamp(1e-4, 6.0) };
        let mut x = x * c.drive;
        if c.drive > 1.001 && (c.model < LADDER || c.model > 11) {
            x = x.tanh();
        }
        match c.model {
            0 => x,
            1..=6 => {
                let (lp, bp, hp) = self.svf[0].tick(x, g, c.k);
                match c.model {
                    1 => lp,
                    2 => self.svf[1].tick(lp, g, c.k.max(1.0)).0,
                    3 => hp,
                    4 => self.svf[1].tick(hp, g, c.k.max(1.0)).2,
                    5 => bp * c.k.max(0.5),
                    _ => lp + hp,
                }
            }
            7 | 8 => self.ladder(x, g, c.k, c.model == 8),
            9 => self.diode(x, g, c.k),
            10 | 11 => self.ms20(x, g, c.k, c.model == 11),
            12 | 13 => self.comb(c, x, push),
            _ => {
                let mut y = 0.0;
                for (f, (g, k, gain)) in self.svf.iter_mut().zip(c.vowel) {
                    let g = if push == 0.0 { g } else { (g * push.exp2()).min(6.0) };
                    y += f.tick(x, g, k).1 * k * gain;
                }
                2.5 * y
            }
        }
    }

    /// 四节晶体管梯形。共振大了低音会塌下去——补回来一部分，留一点塌。
    fn ladder(&mut self, x: f64, g: f64, k: f64, two: bool) -> f64 {
        let a = g / (1.0 + g);
        let s = &mut self.s;
        // 不算饱和先解出反馈，再饱和
        let rest = s.iter().fold(0.0, |y, s| y * a + s / (1.0 + g));
        let u = ((1.0 + 0.6 * k) * x * HEAT - k * rest) / (1.0 + k * a.powi(4));
        let mut y = u.tanh();
        let mut tap = 0.0;
        for (i, s) in s.iter_mut().enumerate() {
            let v = (y - *s) * a;
            y = v + *s;
            *s = y + v;
            if i == 1 {
                tap = y;
            }
        }
        (if two { tap } else { y }) / HEAT
    }

    /// 四节二极管梯形：每一节都被下一节牵着，下坡缓、共振尖而黏。
    fn diode(&mut self, x: f64, g: f64, k: f64) -> f64 {
        let s = &mut self.s;
        // y_i = a_i · y_{i-1} + b_i，从最后一节往前解
        let (mut a, mut b) = ([0.0; 4], [0.0; 4]);
        (a[3], b[3]) = (g / (1.0 + g), s[3] / (1.0 + g));
        for i in (1..3).rev() {
            let d = 1.0 / (1.0 + 2.0 * g - g * a[i + 1]);
            (a[i], b[i]) = (g * d, (s[i] + g * b[i + 1]) * d);
        }
        let d = 1.0 / (1.0 + 2.0 * g - g * a[1]);
        (a[0], b[0]) = (g * d, (s[0] + g * b[1]) * d);
        let (whole, rest) = a.iter().zip(&b).fold((1.0, 0.0), |(w, r), (a, b)| (w * a, r * a + b));
        let u = ((1.0 + 0.6 * k) * x * HEAT - k * rest) / (1.0 + k * whole);
        let mut y = u.tanh();
        for i in 0..4 {
            y = a[i] * y + b[i];
            s[i] = 2.0 * y - s[i];
        }
        y / HEAT
    }

    /// MS-20：两节，反馈里串着两个二极管——共振一大就在那里削，叫得又尖又破。
    fn ms20(&mut self, x: f64, g: f64, k: f64, high: bool) -> f64 {
        const BITE: f64 = 0.7;
        let x = x * HEAT;
        let [sa, sb, mut y, _] = self.s;
        // 反馈里有削波，用牛顿法解这一刻的输出（从上一个样本的开始，三步就够）
        let mut f = 0.0;
        for _ in 0..3 {
            let t = (k * y / BITE).tanh();
            f = BITE * t;
            let e = y * (1.0 + g) - sb - g * (sa + g * x + f) / (1.0 + g);
            y -= e / ((1.0 + g) - g / (1.0 + g) * k * (1.0 - t * t));
        }
        let first = (sa + g * x + f) / (1.0 + g);
        let y = (sb + g * first) / (1.0 + g);
        self.s = [2.0 * (first - f) - sa, 2.0 * y - sb, y, 0.0];
        let bend = 1.0 - (k * y / BITE).tanh().powi(2);
        let band = first - y;
        (if high { x - y - 2.0 * band + k * bend * band } else { y }) / HEAT
    }

    /// 梳状：声音绕一圈回来加上自己，绕一圈多久就是什么音高——一根弦、一根管。`comb-` 回来的时候翻个面：只剩单数的泛音，像一头堵住的管子。
    fn comb(&mut self, c: &Coef, x: f64, push: f64) -> f64 {
        if self.line.is_empty() {
            // 20 Hz、96 kHz 是 4800 个样本；192 kHz 的声卡两倍过采样再翻两番
            self.line = vec![0.0; 1 << 15];
        }
        let mask = self.line.len() - 1;
        let want = if push == 0.0 { c.round } else { (c.round * (-push).exp2()).max(2.0) }.min((mask - 4) as f64);
        self.round = if self.round == 0.0 { want } else { self.round + (want - self.round) * 0.02 };
        let back = self.at as f64 + self.line.len() as f64 - self.round;
        let (i, t) = (back as usize, back.fract());
        let read = |d: usize| self.line[(i + d + mask) & mask];
        let (a, b, e, f) = (read(0), read(1), read(2), read(3));
        let old = b + 0.5 * t * (e - a + t * (2.0 * a - 5.0 * b + 4.0 * e - f + t * (3.0 * (b - e) + f - a)));
        self.worn += (old - self.worn) * (1.0 - c.dull);
        let sign = if c.model == 13 { -1.0 } else { 1.0 };
        // 绕得久的攒得响：输入先压小，压一半（全压的话，敲一下就没声了）
        let loud = (1.0 - c.keep).powf(0.25);
        let y = x * loud + sign * c.keep * self.worn;
        self.line[self.at] = if y.abs() > 1.5 { y.signum() * (1.5 + (y.abs() - 1.5).tanh()) } else { y };
        self.at = (self.at + 1) & mask;
        1.6 * y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SR: f64 = 96_000.0;

    fn run(model: &str, cutoff: f64, res: f64, morph: f64, x: impl Fn(usize) -> f64) -> Vec<f64> {
        let m = FILTERS.iter().position(|f| *f == model).unwrap();
        let (c, mut f) = (Coef::new(m, cutoff, res, morph, 0.0, SR), Cell::default());
        (0..48_000).map(|i| f.tick(&c, x(i), 0.0)).collect()
    }
    fn at(y: &[f64], hz: f64) -> f64 {
        let y = &y[24_000..];
        let (a, b) = y.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| {
            let p = 2.0 * PI * hz * i as f64 / SR;
            (a + v * p.cos(), b + v * p.sin())
        });
        2.0 * a.hypot(b) / y.len() as f64
    }
    fn gain(model: &str, cutoff: f64, res: f64, hz: f64) -> f64 {
        20.0 * (at(&run(model, cutoff, res, 0.0, |i| 0.01 * (2.0 * PI * hz * i as f64 / SR).sin()), hz) / 0.01).log10()
    }

    #[test]
    fn slopes_and_peaks_sit_where_they_should() {
        for m in ["ladder", "ladder12", "diode", "ms20"] {
            assert!(gain(m, 1000.0, 0.0, 60.0).abs() < 1.5, "{m} passes the lows: {}", gain(m, 1000.0, 0.0, 60.0));
            assert!(gain(m, 1000.0, 0.0, 8000.0) < -25.0, "{m} cuts the highs");
            // 共振的峰就在截止上
            let peak = |hz: f64| gain(m, 1000.0, 0.85, hz);
            assert!(peak(1000.0) > peak(700.0) + 3.0 && peak(1000.0) > peak(1400.0) + 3.0, "{m}: {} {} {}", peak(700.0), peak(1000.0), peak(1400.0));
        }
        assert!(gain("ms20hp", 1000.0, 0.0, 100.0) < -30.0 && gain("ms20hp", 1000.0, 0.0, 10_000.0).abs() < 1.0);
        // 梳状：响在音高和它的倍数上；翻面的只响在单数倍上
        assert!(gain("comb", 220.0, 0.8, 440.0) > gain("comb", 220.0, 0.8, 330.0) + 15.0);
        assert!(gain("comb-", 220.0, 0.8, 220.0) > gain("comb-", 220.0, 0.8, 440.0) + 15.0);
    }

    #[test]
    fn stays_bounded_and_whistles_at_the_top() {
        for m in &FILTERS[1..] {
            for (cut, res) in [(30.0, 1.0), (900.0, 1.0), (20_000.0, 1.0), (900.0, 0.0)] {
                let y = run(m, cut, res, 0.5, |i| if i % 200 < 100 { 3.0 } else { -3.0 });
                assert!(y.iter().all(|v| v.is_finite() && v.abs() < 60.0), "{m} {cut} {res}");
            }
        }
        // 踢一下，共振到头的自己一直响，音高就是截止
        for m in ["ladder", "ms20"] {
            let y = run(m, 1000.0, 1.0, 0.0, |i| if i < 50 { 0.5 } else { 0.0 });
            let turns = y[24_000..].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f64 / 0.25;
            assert!(at(&y, turns) > 0.1 && (turns / 1000.0 - 1.0).abs() < 0.06, "{m}: {turns} Hz, {}", at(&y, turns));
        }
    }
}
