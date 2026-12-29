//! 会响的东西：一根弦、一根管、一条金属、一块板、一张皮、一口钟、一只玻璃杯，和让它响的手。
//!
//! 东西都是一组会响的音（模态）：各在哪、多久落下去、在哪碰它各有多容易响——都照物理来；所以音准，也能从一种材料慢慢变成另一种。
//! 手有两类：碰一下就走的（拨、敲），和一直在那儿的（拉弓、吹簧片、吹气）。后一类和东西互相推：弓粘住又滑开，簧片被管里的气压顶开又关上，
//! 所以有起音、有压力不够发不出声、有压过头的破音。振荡器和噪声也能灌进去。

use std::f64::consts::PI;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::synth_filter::Svf;

pub const SHAPES: &[&str] = &["off", "string", "pipe", "tube", "bar", "wood", "plate", "skin", "bell", "glass"];
pub const PLAYS: &[&str] = &["none", "pluck", "strike", "bow", "reed", "blow"];
const MODES: usize = 128;
const LANES: usize = 8;

/// 共鸣体。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Body {
    /// 见 [`SHAPES`]。
    pub shape: String,
    /// 能变成的另一样（空的：不变），和变到哪了（0 … 1）。
    #[serde(skip_serializing_if = "String::is_empty")]
    pub to: String,
    pub morph: f64,
    /// 怎么让它响，见 [`PLAYS`]。`none`：只有振荡器和噪声灌进去的。
    pub play: String,
    /// 多用力（弓、气一直在用力）。
    pub force: f64,
    /// 拨片、槌子多硬；弓压多紧；簧片多大口；吹得多尖。
    pub hard: f64,
    /// 碰在哪：0 头上，0.5 正中。
    pub at: f64,
    /// 中央 C 上多少秒落下去 60 dB（高的短、低的长）。
    pub decay: f64,
    /// 高的音比低的快落多少：0 金属，1 木头。
    pub damp: f64,
    /// 多硬：泛音往上撑开（钢琴的低音弦）。
    pub stiff: f64,
    /// 振荡器和噪声灌进去多少；原来的声音还留多少。
    pub input: f64,
    pub dry: f64,
    pub level: f64,
    /// 各个音往左右散多开。
    pub wide: f64,
    /// 手自己的声音：吹的气声、弓毛的沙沙、敲下去那一声"笃"。
    pub noise: f64,
    /// 装在琴箱上多少，琴箱多大（1 小提琴，2 大提琴）。琴箱的共鸣不跟着音高走：同一根弦，每个音的亮暗都不一样，揉弦时一闪一闪。
    #[serde(rename = "box")]
    pub case: f64,
    pub box_size: f64,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            shape: "off".into(),
            to: String::new(),
            morph: 0.0,
            play: "pluck".into(),
            force: 0.6,
            hard: 0.5,
            at: 0.13,
            decay: 3.0,
            damp: 0.4,
            stiff: 0.0,
            input: 0.0,
            dry: 0.0,
            level: 0.7,
            wide: 0.3,
            noise: 0.3,
            case: 0.0,
            box_size: 1.0,
        }
    }
}

impl Body {
    pub fn is_off(&self) -> bool {
        self.shape == "off"
    }
}

/// 长方的板：两个方向各振几段，照高低排好。
fn plate() -> &'static [(f64, f64, f64)] {
    static P: OnceLock<Vec<(f64, f64, f64)>> = OnceLock::new();
    P.get_or_init(|| {
        let a = 1.37f64;
        let mut v: Vec<_> =
            (1..40).flat_map(|m| (1..40).map(move |n| (f64::from(m), f64::from(n)))).map(|(m, n)| ((m * m + a * a * n * n) / (1.0 + a * a), m, n)).collect();
        v.sort_by(|x, y| x.0.total_cmp(&y.0));
        v.truncate(MODES);
        v
    })
}

/// 第 `i` 个音（0 起）是第一个的几倍高、在 `at` 碰它有多容易响。
fn mode(shape: &str, i: usize, at: f64) -> (f64, f64) {
    const SKIN: [f64; 24] = [
        1.0, 1.594, 2.136, 2.296, 2.653, 2.918, 3.156, 3.501, 3.600, 3.652, 4.060, 4.154, 4.230, 4.601, 4.610, 4.832, 4.904, 5.084, 5.132, 5.412, 5.541, 5.553,
        5.651, 5.977,
    ];
    const BELL: [f64; 14] = [0.5, 1.0, 1.183, 1.506, 2.0, 2.514, 2.662, 3.011, 4.166, 5.433, 6.796, 8.215, 9.640, 11.07];
    let n = i as f64 + 1.0;
    match shape {
        "pipe" => (n, (n * PI * at * 0.5).cos()),
        "tube" => (2.0 * n - 1.0, ((n - 0.5) * PI * at).cos()),
        "bar" => (((2.0 * n + 1.0) / 3.0112).powi(2), ((n + 1.0) * PI * at).cos()),
        // 木琴、马林巴的木条底下挖掉一块，第二个音正好调到两个八度，第三个高三个八度多；夹在中间的是木条扭着振的，轻得多
        "wood" => {
            const WOOD: [(f64, f64); 12] = [
                (1.0, 1.0),
                (2.87, 0.12),
                (4.0, 1.0),
                (5.93, 0.2),
                (9.1, 0.3),
                (10.0, 1.0),
                (11.3, 0.4),
                (15.4, 0.3),
                (16.8, 0.8),
                (18.9, 0.4),
                (22.1, 0.3),
                (24.5, 0.6),
            ];
            let (r, much) = WOOD.get(i).copied().unwrap_or((24.5 + 3.7 * (n - 12.0), 0.4));
            (r, much * ((r.sqrt() + 1.0) * PI * at).cos())
        }
        "plate" => {
            let (r, m, k) = plate()[i];
            (r, (m * PI * (0.04 + 0.46 * at * 2.0)).sin() * (k * PI * 0.37).sin())
        }
        // 敲正中只有一圈圈的那几个响，敲边上别的都出来
        "skin" => (SKIN.get(i).copied().unwrap_or(5.977 + 0.11 * (n - 24.0)), if matches!(i, 0 | 3 | 8 | 15) { 1.0 } else { 1.0 - (at * 2.0).powi(2) }),
        "bell" => (BELL.get(i).copied().unwrap_or(11.07 + 1.43 * (n - 14.0)), if i == 0 { 0.5 } else { 1.0 }),
        "glass" => {
            let of = |k: f64| k * (k * k - 1.0) / (k * k + 1.0).sqrt();
            (of(n + 1.0) / of(2.0), 1.0)
        }
        _ => (n, (n * PI * at).sin()),
    }
}

/// 前 `n` 个音各是第一个的几倍高（编辑页画图用）。
pub fn ratios(shape: &str, n: usize) -> Vec<f64> {
    (0..n.min(MODES)).map(|i| mode(shape, i, 0.0).0).collect()
}

/// 弓和弦：一起走的时候粘着，滑开了就只剩一点摩擦，滑得越快越少（速度都以弓速为 1）。
fn grip(d: f64) -> (f64, f64) {
    let (stick, slide, fall) = (0.03, 0.25, 3.0);
    let (t, w) = ((d / stick).tanh(), 1.0 / (1.0 + d.abs() / fall));
    let m = slide + (1.0 - slide) * w;
    (t * m, (1.0 - t * t) / stick * m - t * (1.0 - slide) * w * w / fall * d.signum())
}

/// 簧片放进来多少气：`d` 是嘴里比管里高多少，到 1 簧片就关死了。
fn reed(d: f64) -> (f64, f64) {
    if d >= 1.0 {
        return (0.0, 0.0);
    }
    let q = (d.abs() + 0.02).sqrt();
    let (r, dr) = (d / q, (0.5 * d.abs() + 0.02) / (q * q * q));
    ((1.0 - d) * r, (1.0 - d) * dr - r)
}

/// 琴箱：一堆不跟着音高走的共鸣，照小提琴录音里各个音的泛音补平以后的样子（270 Hz 以下没有，500 到 4000 平，再往上很快没了）。
const CASE: usize = 40;

#[derive(Clone)]
struct Case {
    re: [f32; CASE],
    im: [f32; CASE],
    pr: [f32; CASE],
    pi: [f32; CASE],
    feed: [f32; CASE],
    side: [f32; CASE],
}

impl Case {
    fn new(size: f64, sr: f64) -> Self {
        const LEAN: [(f64, f64); 9] =
            [(200.0, -24.0), (275.0, -3.0), (450.0, 2.0), (1000.0, 1.0), (2000.0, 0.0), (4000.0, 1.0), (5000.0, -3.0), (6400.0, -10.0), (9000.0, -20.0)];
        let mut c = Self { re: [0.0; CASE], im: [0.0; CASE], pr: [0.0; CASE], pi: [0.0; CASE], feed: [0.0; CASE], side: [0.0; CASE] };
        let mut f = 275.0;
        for i in 0..CASE {
            // 每一把琴都不一样；这一把是这样的
            let dice = |k: f64| ((i as f64 + 1.0) * k).sin().abs().fract();
            let j = LEAN.iter().rposition(|l| l.0 <= f).unwrap_or(0).min(LEAN.len() - 2);
            let (a, b) = (LEAN[j], LEAN[j + 1]);
            let db = a.1 + (b.1 - a.1) * (f / a.0).ln() / (b.0 / a.0).ln() + 16.0 * (dice(78.233) - 0.5);
            let hz = f / size.clamp(0.3, 4.0);
            let (w, d) = (2.0 * PI * hz / sr, (-PI * hz * 0.03 / sr).exp());
            (c.pr[i], c.pi[i]) = ((d * w.cos()) as f32, (d * w.sin()) as f32);
            // 低处共鸣稀：一正一反，中间的音才不会被两边抵消掉
            let up = if i < 6 { i % 2 == 0 } else { dice(12.989) > 0.5 };
            let sign = if up { 1.0 } else { -1.0 };
            c.feed[i] = (sign * 2.0 * (1.0 - d) * 10f64.powf(db / 20.0)) as f32;
            c.side[i] = (0.5 * (i as f64 * 2.4).sin()) as f32;
            f *= if i < 3 { [1.65, 1.2, 1.3][i] } else { 1.045 + 0.06 * dice(37.719) };
        }
        c
    }

    #[inline]
    fn tick(&mut self, x: f64) -> (f64, f64) {
        let (x, mut m, mut s) = (x as f32, [0.0f32; LANES], [0.0f32; LANES]);
        for (((((re, im), pr), pi), feed), side) in self
            .re
            .as_chunks_mut::<LANES>()
            .0
            .iter_mut()
            .zip(self.im.as_chunks_mut::<LANES>().0.iter_mut())
            .zip(self.pr.as_chunks::<LANES>().0)
            .zip(self.pi.as_chunks::<LANES>().0)
            .zip(self.feed.as_chunks::<LANES>().0)
            .zip(self.side.as_chunks::<LANES>().0)
        {
            for j in 0..LANES {
                let (a, b) = (re[j], im[j]);
                re[j] = pr[j] * a - pi[j] * b + feed[j] * x;
                im[j] = pi[j] * a + pr[j] * b;
                m[j] += re[j];
                s[j] += side[j] * re[j];
            }
        }
        let (m, s) = (f64::from(m.iter().sum::<f32>()), f64::from(s.iter().sum::<f32>()));
        (m + s, m - s)
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Hand {
    #[default]
    None,
    Pluck,
    Strike,
    Bow,
    Reed,
    Blow,
}

/// 一个音的共鸣体现在的样子。
#[derive(Clone)]
pub struct BodyState {
    n: usize,
    re: [f32; MODES],
    im: [f32; MODES],
    pr: [f32; MODES],
    pi: [f32; MODES],
    /// 手碰在哪：每个音有多容易响；推一下动多少；振荡器灌进来推多少；左右各听到多少。
    phi: [f32; MODES],
    push: [f32; MODES],
    feed: [f32; MODES],
    left: [f32; MODES],
    right: [f32; MODES],
    hand: Hand,
    /// 推一下，手底下动多少。
    give: f64,
    /// 每个音是第一个的几倍高、碰着多容易响、落得快多少：换了东西、换了地方才重算。
    table: [(f64, f64, f64); MODES],
    shape: [f64; 4],
    seen: [f64; 6],
    case: Option<(f64, Case)>,
    boxed: f64,
    /// 手自己的声音：多响、敲那一声还剩多少、每个样本剩几成、从哪儿亮。
    noise: f64,
    knock: f64,
    fade: f64,
    colour: f64,
    rub: [Svf; 2],
    /// 金属、玻璃：敲的那一下是在它里头响的，不是外面另一声；几成在里头，推多大劲。
    ring: f64,
    shake: f64,
    /// 手没有那么稳：慢慢地轻一点重一点。
    sway: f64,
    /// 要不要碰一下（力度）。
    hit: Option<f64>,
    held: bool,
    /// 弓、气现在使了几成劲。
    grip: f64,
    ease: f64,
    force: f64,
    hard: f64,
    bite: f64,
    lift: f64,
    last: f64,
}

/// 这一小段的旋钮（调制已经加上去了）。
#[derive(Clone, Copy)]
pub struct Knobs {
    pub hz: f64,
    pub morph: f64,
    pub force: f64,
    pub hard: f64,
    pub at: f64,
    pub damp: f64,
}

impl BodyState {
    pub fn new() -> Self {
        Self {
            n: 0,
            re: [0.0; MODES],
            im: [0.0; MODES],
            pr: [0.0; MODES],
            pi: [0.0; MODES],
            phi: [0.0; MODES],
            push: [0.0; MODES],
            feed: [0.0; MODES],
            left: [0.0; MODES],
            right: [0.0; MODES],
            hand: Hand::None,
            give: 0.0,
            table: [(0.0, 0.0, 0.0); MODES],
            shape: [f64::NAN; 4],
            seen: [f64::NAN; 6],
            case: None,
            boxed: 0.0,
            noise: 0.0,
            knock: 0.0,
            fade: 0.0,
            colour: 0.0,
            rub: [Svf::default(); 2],
            ring: 0.0,
            shake: 0.0,
            sway: 0.0,
            hit: None,
            held: false,
            grip: 0.0,
            ease: 0.0,
            force: 0.0,
            hard: 0.0,
            bite: 1.0,
            lift: 1.0,
            last: 0.0,
        }
    }

    pub fn start(&mut self, velocity: f64, clear: bool) {
        if clear {
            (self.re, self.im) = ([0.0; MODES], [0.0; MODES]);
            (self.grip, self.last, self.knock, self.rub) = (0.0, 0.0, 0.0, [Svf::default(); 2]);
            if let Some((_, c)) = &mut self.case {
                (c.re, c.im) = ([0.0; CASE], [0.0; CASE]);
            }
        }
        (self.hit, self.held) = (Some(velocity), true);
    }

    pub fn control(&mut self, b: &Body, k: Knobs, held: bool, sr: f64) {
        self.held = held;
        let clamp = |x: f64| x.clamp(0.0, 1.0);
        let (morph, at, damp) = (clamp(k.morph), clamp(k.at), clamp(k.damp));
        (self.force, self.hard) = (clamp(k.force), clamp(k.hard));
        self.hand = match b.play.as_str() {
            "pluck" => Hand::Pluck,
            "strike" => Hand::Strike,
            "bow" => Hand::Bow,
            "reed" => Hand::Reed,
            "blow" => Hand::Blow,
            _ => Hand::None,
        };
        // 弓和气：几十毫秒才使上劲，松手也不是一下子没的
        self.ease = 1.0 - (-1.0 / (sr * if held { 0.018 } else { 0.03 })).exp();
        (self.boxed, self.noise) = (clamp(b.case), b.noise.max(0.0));
        if self.boxed > 0.0 && self.case.as_ref().is_none_or(|c| c.0 != b.box_size) {
            self.case = Some((b.box_size, Case::new(b.box_size, sr)));
        }
        let shape = [morph, at, damp, b.stiff];
        if shape != self.shape {
            self.shape = shape;
            self.shape_up(b, morph, at, damp);
            self.seen[0] = f64::NAN;
        }
        let seen = [k.hz, damp, b.decay, b.wide, b.input, b.level];
        if seen != self.seen {
            self.seen = seen;
            // 弦越短压得越轻，不然被弓拽低
            self.lift = (300.0 / k.hz).min(1.0).powf(0.7);
            self.tune(b, k.hz, damp, sr);
        }
        self.shake = 0.12 * self.ring * self.noise * 440.0 / k.hz;
        let tone = match self.hand {
            Hand::Bow => 4500.0,
            Hand::Blow => 1600.0,
            Hand::Reed => 2000.0,
            _ => 600.0 * 9f64.powf(self.hard),
        };
        self.colour = (PI * tone / sr).tan();
        // 敲一下那声"笃"：真的木琴、鼓上量的，二十分之一秒就没了；软的槌子闷一点、长一点
        self.fade = (-6.91 / (sr * (0.09 - 0.05 * self.hard))).exp();
        if let Some(v) = self.hit.take() {
            self.touch(v, k.hz);
        }
    }

    fn shape_up(&mut self, b: &Body, morph: f64, at: f64, damp: f64) {
        let morph = if b.to.is_empty() { 0.0 } else { morph };
        let metal = |s: &str| f64::from(u8::from(matches!(s, "bar" | "plate" | "bell" | "glass")));
        self.ring = metal(&b.shape) * (1.0 - morph) + metal(&b.to) * morph;
        let soft = matches!(b.shape.as_str(), "string" | "pipe" | "tube");
        for (i, slot) in self.table.iter_mut().enumerate() {
            let (mut r, mut phi) = mode(&b.shape, i, at);
            if morph > 0.0 {
                let (r2, p2) = mode(&b.to, i, at);
                r = (r.ln() * (1.0 - morph) + r2.ln() * morph).exp();
                phi = phi * (1.0 - morph) + p2 * morph;
            }
            // 吹气推的是整个东西，不分哪儿
            if self.hand == Hand::Blow {
                phi = 1.0;
            }
            // 弓毛有宽度：硬的东西高处一个波比它还短，拉不动
            if self.hand == Hand::Bow && !soft {
                phi *= r.max(1.0).powf(-1.2);
            }
            if b.stiff > 0.0 {
                let s = 0.004 * b.stiff * b.stiff;
                r *= ((1.0 + s * r * r) / (1.0 + s)).sqrt();
            }
            // 高的落得快：木头照平方多一点走，金属几乎一样快
            *slot = (r, phi, r.max(0.2).powf(2.2 * damp));
        }
        // 离琴马越近，要压得越紧；硬的东西轻轻带着就响，压重了反而被弓拽跑了调
        self.bite = if soft { (0.13 / at.clamp(0.04, 0.5)).sqrt() } else { 0.05 };
    }

    fn tune(&mut self, b: &Body, hz: f64, damp: f64, sr: f64) {
        let mut first = 6.91 / (b.decay.max(0.02) * (261.63 / hz).sqrt());
        // 吹的：落得太慢，气要很久才推得动它
        let blow = self.hand == Hand::Blow;
        if blow {
            first = first.max(35.0);
        }
        let drive = if blow { 2.0 * first / sr } else { 4.0 * hz / sr * if self.hand == Hand::Reed { 2.0 } else { 1.0 } };
        let feed = b.input * (2.0 * first / sr).powf(0.75);
        let (mut n, mut give) = (0, 0.0);
        for (i, (r, phi, dull)) in self.table.iter().copied().enumerate() {
            let f = hz * r;
            if f > 18_000.0_f64.min(sr * 0.42) {
                break;
            }
            let loss = first * dull * (1.0 + (f / 9000.0).powi(2) * damp);
            let (d, (sin, cos)) = ((-loss / sr).exp(), (2.0 * PI * f / sr).sin_cos());
            (self.pr[i], self.pi[i]) = ((d * cos) as f32, (d * sin) as f32);
            // 吹：照自己落多快来推（起音快慢跟着 decay）；弓、簧片：照弦有多长来推
            let push = phi * drive;
            (self.phi[i], self.push[i]) = (phi as f32, push as f32);
            // 这一刻推的只算一半（另一半是下一刻的）：算整个的话，东西会被凭空托住，弓就粘死了
            give += 0.5 * phi * push;
            self.feed[i] = (feed * phi) as f32;
            let s = b.wide * if i == 0 { 0.0 } else { (i as f64 * 2.4).sin() };
            // 快到顶的淡掉：音高往上滑的时候，它们不是一下子没的
            let fade = b.level * ((18_000.0 - f) / 3000.0).clamp(0.0, 1.0);
            (self.left[i], self.right[i]) = ((fade * (1.0 + s)) as f32, (fade * (1.0 - s)) as f32);
            n = i + 1;
        }
        self.re[n..].fill(0.0);
        self.im[n..].fill(0.0);
        (self.n, self.give) = (n, give);
    }

    /// 拨一下、敲一下：每个音得多少，照手有多宽、碰了多久。
    fn touch(&mut self, velocity: f64, hz: f64) {
        if !matches!(self.hand, Hand::Pluck | Hand::Strike) {
            return;
        }
        // 用力的更亮
        let hard = (self.hard + 0.35 * (velocity - 0.75)).clamp(0.0, 1.0);
        let mut give = [0.0f64; MODES];
        for (i, g) in give.iter_mut().enumerate().take(self.n) {
            let f = f64::from(self.pi[i]).atan2(f64::from(self.pr[i]));
            let r = f / f64::from(self.pi[0]).atan2(f64::from(self.pr[0]));
            *g = f64::from(self.phi[i])
                * if self.hand == Hand::Pluck {
                    // 拉开一个角再放手：越高的越少；手指越软，高的越没有
                    (-(r / (3.0 + 70.0 * hard * hard)).powi(2)).exp() / r.max(0.5)
                } else {
                    // 槌子碰着多久：软的 8 毫秒，硬的四分之一毫秒；比它快的音推了又拉回来，不响
                    let x = r * hz * 0.008 * 0.03f64.powf(hard) * (261.63 / hz).sqrt();
                    1.0 / (1.0 + x * x).powf(1.5)
                };
        }
        let whole = give.iter().map(|g| g * g).sum::<f64>().sqrt().max(1e-9);
        let gain = 1.1 * self.force / whole;
        self.knock = self.force * if self.hand == Hand::Pluck { 0.35 } else { 1.6 };
        for (i, g) in give.iter().enumerate().take(self.n) {
            // 正在响的被手按掉大半
            self.re[i] *= 0.35;
            self.im[i] = 0.35 * self.im[i] - (g * gain) as f32;
        }
    }

    /// 一个样本。`x`：振荡器和噪声；`noise`：-1 … 1，弓毛和气流本来就不匀。
    #[inline]
    pub fn tick(&mut self, x: f64, noise: f64) -> (f64, f64) {
        let n = self.n.div_ceil(LANES) * LANES;
        let mut sum = [0.0f32; LANES];
        for ((((re, im), pr), pi), phi) in self.re[..n]
            .as_chunks_mut::<LANES>()
            .0
            .iter_mut()
            .zip(self.im[..n].as_chunks_mut::<LANES>().0.iter_mut())
            .zip(self.pr[..n].as_chunks::<LANES>().0)
            .zip(self.pi[..n].as_chunks::<LANES>().0)
            .zip(self.phi[..n].as_chunks::<LANES>().0)
        {
            for j in 0..LANES {
                let (a, b) = (re[j], im[j]);
                re[j] = pr[j] * a - pi[j] * b;
                im[j] = pi[j] * a + pr[j] * b;
                sum[j] += phi[j] * re[j];
            }
        }
        let mut force = 0.0;
        let mut gain = 1.0;
        if matches!(self.hand, Hand::Bow | Hand::Reed | Hand::Blow) {
            // 约 3 Hz 的慢晃
            self.sway += (noise * 175.0 - self.sway) * 2e-4;
            self.grip += (f64::from(u8::from(self.held)) - self.grip) * self.ease;
            let free = f64::from(sum.iter().sum::<f32>());
            force = self.hold(free, noise);
            gain = match self.hand {
                // 弦滑回去比弓快得多，硬东西只跟着弓的快慢动：补平
                Hand::Bow => (0.12 + 0.3 * self.force) * if self.bite > 0.1 { f64::from(self.phi[0]).abs() } else { 2.5 },
                Hand::Reed => 0.8,
                _ => 0.5 * self.force,
            };
        }
        if self.hand == Hand::Strike && self.knock > 1e-6 {
            force = self.shake * self.knock * noise;
        }
        let (f, x, mut l, mut r) = (force as f32, x as f32, [0.0f32; LANES], [0.0f32; LANES]);
        for ((((re, push), feed), left), right) in self.re[..n]
            .as_chunks_mut::<LANES>()
            .0
            .iter_mut()
            .zip(self.push[..n].as_chunks::<LANES>().0)
            .zip(self.feed[..n].as_chunks::<LANES>().0)
            .zip(self.left[..n].as_chunks::<LANES>().0)
            .zip(self.right[..n].as_chunks::<LANES>().0)
        {
            for j in 0..LANES {
                re[j] += push[j] * f + feed[j] * x;
                l[j] += left[j] * re[j];
                r[j] += right[j] * re[j];
            }
        }
        let soft = |v: f64| if v.abs() > 0.8 { v.signum() * (0.8 + 0.7 * ((v.abs() - 0.8) / 0.7).tanh()) } else { v };
        let (mut l, mut r) = (gain * f64::from(l.iter().sum::<f32>()), gain * f64::from(r.iter().sum::<f32>()));
        if self.noise > 0.0 {
            let much = match self.hand {
                // 刚吹上去那一下气最多
                Hand::Blow => 0.13 * self.force * self.grip * (1.0 + 1.5 * (1.0 - self.grip)),
                Hand::Bow => 0.05 * self.force * self.grip,
                Hand::Reed => 0.04 * self.force * self.grip,
                _ => self.knock * (1.0 - 0.85 * self.ring),
            };
            self.knock *= self.fade;
            if much > 1e-6 {
                let mut rub = self.rub[0].tick(noise * much, self.colour, 1.4).1;
                // 管子里的气是绵的：上头的嘶声再收一道
                if self.hand == Hand::Blow {
                    rub = self.rub[1].tick(rub, 2.0 * self.colour, 1.4).0;
                }
                // 带通宽一倍响度就高一截：补平
                let hiss = 2.0 * rub * self.noise * (0.13 / self.colour).sqrt() * 2.0;
                (l, r) = (l + hiss, r + hiss);
            }
        }
        if let Some((_, c)) = self.case.as_mut().filter(|_| self.boxed > 0.0) {
            let (a, b) = c.tick(0.5 * (l + r));
            (l, r) = (l + (1.6 * a - l) * self.boxed, r + (1.6 * b - r) * self.boxed);
        }
        (soft(l), soft(r))
    }

    /// 弓、簧片、气这一刻推多少。手和东西互相顶，得一起解（牛顿法，从上一个样本的开始）。
    fn hold(&mut self, free: f64, noise: f64) -> f64 {
        if self.grip < 1e-4 {
            return 0.0;
        }
        match self.hand {
            Hand::Bow => {
                let press = (2.5 + 14.0 * self.hard) * self.bite * self.grip * self.lift;
                let want = self.grip * (1.0 + 0.02 * noise + 0.06 * self.sway) - free;
                // 摩擦最多是压力那么大，答案一定在这中间；牛顿法跑出去了就折半
                let c = self.give * press;
                let (mut lo, mut hi, mut d) = (want - c, want + c, self.last);
                for _ in 0..8 {
                    if !(d > lo && d < hi) {
                        d = 0.5 * (lo + hi);
                    }
                    let (m, dm) = grip(d);
                    let off = d - want + c * m;
                    if off > 0.0 {
                        hi = d;
                    } else {
                        lo = d;
                    }
                    if off.abs() < 1e-5 {
                        break;
                    }
                    d -= off / (1.0 + c * dm);
                }
                self.last = d;
                press * grip(d).0
            }
            Hand::Reed => {
                let (breath, open) = (self.grip * (0.38 + 0.5 * self.force) * (1.0 + 0.02 * noise + 0.03 * self.sway), 0.2 + 0.5 * self.hard);
                let mut p = self.last;
                for _ in 0..4 {
                    let (u, du) = reed(breath - p);
                    let slope = 1.0 + self.give * open * du;
                    p -= ((p - free - self.give * open * u) / slope.max(0.3)).clamp(-0.3, 0.3);
                }
                self.last = p;
                open * reed(breath - p).0
            }
            _ => {
                // 气流跟着管里的空气左右摆，摆到头就到头了；偏一点吹，双数的泛音也出来
                let lean = 0.15 * self.hard;
                let k = 3.0 + 5.0 * self.hard;
                self.grip * ((k * (free + lean + 0.1 * noise + 0.05 * self.sway)).tanh() - (k * lean).tanh()) * 0.8
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SR: f64 = 96_000.0;

    fn run(b: &Body, hz: f64, seconds: f64) -> Vec<f64> {
        let mut s = BodyState::new();
        s.start(0.8, true);
        let mut seed = 1u32;
        let mut out = Vec::new();
        for i in 0..(SR * seconds) as usize {
            if i % 16 == 0 {
                s.control(b, Knobs { hz, morph: b.morph, force: b.force, hard: b.hard, at: b.at, damp: b.damp }, true, SR);
            }
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            out.push(s.tick(0.0, f64::from(seed) / f64::from(u32::MAX) * 2.0 - 1.0).0);
        }
        out
    }
    fn at(y: &[f64], hz: f64) -> f64 {
        let n = y.len() as f64;
        let (a, b) = y.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| {
            let (p, w) = (2.0 * PI * hz * i as f64 / SR, 1.0 - (2.0 * PI * i as f64 / n).cos());
            (a + w * v * p.cos(), b + w * v * p.sin())
        });
        2.0 * a.hypot(b) / n
    }

    #[test]
    fn every_hand_makes_every_body_sound_and_nothing_blows_up() {
        for shape in &SHAPES[1..] {
            for play in &PLAYS[1..] {
                for (force, hard) in [(0.6, 0.5), (1.0, 1.0)] {
                    for hz in [55.0, 440.0, 1760.0] {
                        let b = Body { shape: (*shape).into(), play: (*play).into(), force, hard, case: force, ..Body::default() };
                        let y = run(&b, hz, 0.4);
                        let rms = (y.iter().map(|v| v * v).sum::<f64>() / y.len() as f64).sqrt();
                        assert!(y.iter().all(|v| v.is_finite() && v.abs() < 2.0), "{shape} {play} {hz}");
                        assert!(rms > 0.005, "{shape} {play} {force} {hz}: {rms}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_held_sound_is_in_tune() {
        for (shape, play) in [("string", "bow"), ("tube", "reed"), ("pipe", "blow"), ("glass", "bow")] {
            for hz in [110.0, 440.0] {
                let b = Body { shape: shape.into(), play: play.into(), decay: 0.8, damp: 0.5, ..Body::default() };
                let y = run(&b, hz, 1.2);
                let y = &y[48_000..];
                let best =
                    (-60..=60).max_by(|a, b| at(y, hz * 2f64.powf(f64::from(*a) / 1200.0)).total_cmp(&at(y, hz * 2f64.powf(f64::from(*b) / 1200.0)))).unwrap();
                assert!(i32::abs(best) < 12 && at(y, hz) > 0.05, "{shape} {play} {hz}: {best} cents, {}", at(y, hz));
                // 一头堵着的管子只有单数的泛音
                assert!(shape != "tube" || at(y, 3.0 * hz) > 5.0 * at(y, 2.0 * hz));
            }
        }
    }
}
