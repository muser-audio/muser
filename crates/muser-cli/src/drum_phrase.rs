//! 「来一句」给鼓用的：按鼓件的名字认出这是什么鼓，打一段它该打的节奏。
//! 架子鼓、鼓机：照 loop 库里的节奏型，由 drummer 加花、收尾打过门，再按名字找到这一套里对应的鼓件。
//! 别的打击乐（锣鼓、桑巴、塔布拉、太鼓 …）：下面 `STYLES` 里各自的打法。

use muser_engine::{drum_machine, drummer, instrument, kit, loop_library};

/// 一个鼓件：名字、键。
pub(crate) type Piece = (String, u8);
/// 一下：键、第几拍、多长、力度。
pub(crate) type Hit = (u8, f64, f64, f64);

/// 一件乐器有哪些鼓件（不是鼓就是空的）。
pub(crate) fn pieces(spec: &str) -> Vec<Piece> {
    let inner = instrument::behind_preset(spec);
    let of = |name: &str, keys: &[u8]| keys.first().map(|k| (name.to_string(), *k));
    match inner.strip_prefix("yinse:") {
        Some(r) if drum_machine::is_drum(r) => {
            drum_machine::load(r).map(|l| l.file.pieces.iter().filter_map(|p| of(&p.name, &p.keys)).collect()).unwrap_or_default()
        }
        Some(r) if kit::is_kit(r) => kit::load(r).map(|l| l.file.pieces.iter().filter_map(|p| of(&p.name, &p.keys)).collect()).unwrap_or_default(),
        // 内置的鼓组：有声音的才算（606、CR-78 这些没有边击、通鼓）
        _ if muser_core::is_drum_kit(&inner) => {
            let has = instrument::drum_kit_keys(&inner).unwrap_or_default();
            muser_core::grid::DRUM_PIECES.iter().filter(|p| has.contains(&p.1)).map(|(n, k)| (n.to_string(), *k)).collect()
        }
        _ => Vec::new(),
    }
}

/// 名字里有 `want` 里的一个（先写的先找）、没有 `avoid` 里的：几件都行就要名字最短的（最平常的那一下）。
fn find(p: &[Piece], want: &[&str], avoid: &[&str]) -> Option<u8> {
    want.iter().find_map(|w| p.iter().filter(|(n, _)| n.contains(w) && !avoid.iter().any(|a| n.contains(a))).min_by_key(|(n, _)| n.len()).map(|x| x.1))
}

/// 各家的叫法写成一样的。
fn plain(p: &[Piece]) -> Vec<Piece> {
    p.iter()
        .map(|(n, k)| {
            let mut n = n.to_lowercase();
            for (a, b) in [
                ("hi_hat", "hat"),
                ("hihat", "hat"),
                ("hats", "hat"),
                ("hh_", "hat_"),
                ("kdrum", "kick"),
                ("bass_drum", "kick"),
                ("cr_", "crash_"),
                ("cymbal", "crash"),
                ("s14_b_center", "snare"),
                ("s14_center", "snare"),
                ("s14_sstick", "snare_stick"),
            ] {
                n = n.replace(a, b);
            }
            (n, *k)
        })
        .collect()
}

/// GM 鼓键在这一套里是哪个键。没有的：拿最像的顶上，实在没有就不打。
fn seat(p: &[Piece], gm: u8) -> Option<u8> {
    const SNARE_NOT: &[&str] = &["rim", "stick", "edge", "off", "rest", "whisker", "dig", "tap", "shot", "hand", "flutter", "rc", "2"];
    let snare = || find(p, &["snare"], SNARE_NOT).or_else(|| find(p, &["snare"], &["whisker", "off"]));
    let hat = || find(p, &["hat_closed", "closed_hat", "hat_tight", "hat"], &["open", "pedal", "foot", "half", "splash", "return", "chik", "whisker", "clang"]);
    let ride = || find(p, &["ride"], &["bell", "choke", "edge", "crash", "whisker", "rest", "chain", "2"]);
    let crash = || find(p, &["crash", "china"], &["choke", "whisker", "sus", "bell", "short"]);
    match gm {
        35 | 36 => find(p, &["kick"], &["pedal", "rc", "dirt", "2", "without"]).or_else(|| find(p, &["kick"], &[])),
        38 | 40 => snare().or_else(|| find(p, &["clap"], &[])),
        37 => find(p, &["side_stick", "sidestick", "snare_stick", "side", "rim"], &["whisker", "shot", "tom"]).or_else(snare),
        39 => find(p, &["clap"], &[]).or_else(snare),
        42 => hat().or_else(ride),
        44 => find(p, &["pedal_hat", "hat_pedal", "hat_foot", "hat_chik"], &["splash", "return", "down", "up"]).or_else(hat),
        46 => find(p, &["open_hat", "hat_open", "open", "half"], &["whisker", "kick"]).or_else(hat),
        41 | 43 | 45 | 47 | 48 | 50 => {
            let mut toms: Vec<u8> = p
                .iter()
                .filter(|(n, _)| n.contains("tom") && !["edge", "off", "rim", "cross", "click", "mallet", "whisker", "rc"].iter().any(|a| n.contains(a)))
                .map(|x| x.1)
                .collect();
            toms.sort_unstable();
            let at = [41, 43, 45, 47, 48, 50].iter().position(|k| *k == gm).unwrap_or(0);
            toms.get(at * toms.len() / 6).copied().or_else(snare)
        }
        49 | 52 | 55 | 57 => crash().or_else(ride),
        51 | 59 => ride().or_else(hat),
        _ => muser_core::grid::DRUM_PIECES.iter().find(|x| x.1 == gm).and_then(|x| find(p, &[x.0], &[])),
    }
}

/// 架子鼓、鼓机：名字里说了是哪一路就打哪一路。
fn groove(name: &str) -> &'static str {
    let has = |w: &[&str]| w.iter().any(|w| name.contains(w));
    match () {
        () if has(&["808", "trap"]) => "trap",
        () if has(&["909", "house"]) => "house_basic",
        () if has(&["606", "techno"]) => "techno_drive",
        () if has(&["cr78", "disco"]) => "disco",
        () if has(&["dnb"]) => "dnb_two_step",
        () if has(&["lofi"]) => "lofi",
        () if has(&["brush", "jazz", "virtuosity"]) => "jazz_swing",
        () if has(&["acoustic", "sonor", "ludwig"]) => "funk",
        () => "rock_basic",
    }
}

/// 一行：打哪一件（名字里要有的、不要有的）、重的在第几步、轻的在第几步。
type Line = (&'static [&'static str], &'static [&'static str], &'static [u16], &'static [u16]);
/// 一种打法：一步几拍、来回几步、来几遍、最后一起收的那一步也算一下（只有前面几行打）、必须有前几行、各行。
struct Style {
    step: f64,
    steps: u16,
    times: u16,
    end: usize,
    need: usize,
    lines: &'static [Line],
}

const ALL16: &[u16] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
const STYLES: &[Style] = &[
    // 京剧锣鼓：四击头（大台 仓 仓 才台 仓），接长锤（仓台才台 …），收在一锣上
    Style {
        step: 0.5,
        steps: 24,
        times: 1,
        end: 3,
        need: 3,
        lines: &[
            (&["daluo"], &[], &[2, 4, 8, 12, 16, 20], &[]),
            (&["xiaoluo"], &[], &[1, 2, 4, 7, 8, 12, 13, 16, 17, 20, 21], &[15, 19, 23]),
            (&["naobo", "dacha", "chaoluo"], &["mute"], &[2, 4, 6, 8, 12, 14, 16, 18, 20, 22], &[]),
            (&["bangu", "dagu_rim", "bangzi"], &[], &[0, 10, 11], &[2, 4, 8, 12, 14, 16, 18, 20, 22, 23]),
        ],
    },
    // 桑巴：苏多第二拍开、第一拍闷，凯沙满十六分带重音，坦博林打 teleco-teco
    Style {
        step: 0.25,
        steps: 16,
        times: 4,
        end: 2,
        need: 2,
        lines: &[
            (&["surdo_open"], &[], &[4, 12], &[15]),
            (&["caixa"], &["rim"], &[0, 3, 6, 10, 12], ALL16),
            (&["surdo_muted"], &[], &[0, 8], &[]),
            (&["tamborim_open"], &[], &[0, 2, 4, 5, 7, 9, 11, 12, 14], &[]),
            (&["agogo_high"], &[], &[0, 3, 10], &[14]),
            (&["agogo_low"], &[], &[6, 12], &[]),
            (&["chocalho_forward"], &[], &[], &[0, 2, 4, 6, 8, 10, 12, 14]),
            (&["chocalho_back"], &[], &[], &[1, 3, 5, 7, 9, 11, 13, 15]),
        ],
    },
    // 塔布拉：Keherwa 八拍（dha ge na ti · na ka dhi na）
    Style {
        step: 0.5,
        steps: 8,
        times: 4,
        end: 2,
        need: 2,
        lines: &[
            (&["ghe_long", "ghe"], &["longer"], &[0, 6], &[1]),
            (&["na", "tun"], &["_"], &[0, 4], &[2, 7]),
            (&["te"], &["_"], &[], &[3]),
            (&["ke"], &[], &[], &[5]),
            (&["tun"], &["_"], &[6], &[]),
        ],
    },
    // 甘美兰：小锣数拍，肯当在中间走，大锣管一轮的头尾
    Style {
        step: 0.5,
        steps: 16,
        times: 2,
        end: 1,
        need: 2,
        lines: &[
            (&["gong_ageng"], &[], &[0], &[]),
            (&["kethuk_pelog"], &["open"], &[2, 6, 10, 14], &[]),
            (&["gong_suwukan"], &[], &[8], &[]),
            (&["kempyang_pelog"], &["open"], &[], &[1, 3, 5, 7, 9, 11, 13, 15]),
            (&["ciblon_tak"], &[], &[3, 11], &[5, 13]),
            (&["ciblon_thung"], &[], &[4, 12], &[6]),
            (&["ciblon_dlang"], &[], &[7, 15], &[]),
            (&["ketipung_dhung"], &[], &[14], &[9]),
        ],
    },
    // 太鼓：咚 咚 咚咚 咚，边上敲着
    Style {
        step: 0.25,
        steps: 16,
        times: 4,
        end: 2,
        need: 2,
        lines: &[
            (&["taiko_1"], &["0", "1_", "11"], &[0, 6, 8, 12], &[]),
            (&["taiko_4", "taiko_3"], &[], &[4, 12, 14], &[2, 10, 11]),
            (&["taiko_rims"], &[], &[], &[1, 3, 5, 7, 9, 13, 15]),
            (&["taiko_7"], &[], &[14, 15], &[]),
        ],
    },
    // 行进小鼓：满十六分，重音往前赶
    Style {
        step: 0.25,
        steps: 32,
        times: 2,
        end: 2,
        need: 3,
        lines: &[
            (&["rim_shot"], &["drum", "spock"], &[0, 6, 12, 16, 22, 28], &[]),
            (&["hit"], &["_"], &[3, 9, 19, 25], &[1, 2, 4, 5, 7, 8, 10, 11, 13, 14, 15, 17, 18, 20, 21, 23, 24, 26, 27, 29, 30, 31]),
            (&["ping_shot"], &[], &[14, 30], &[]),
        ],
    },
    // 行进大鼓：五面鼓从小到大一面接一面
    Style {
        step: 0.25,
        steps: 16,
        times: 3,
        end: 5,
        need: 5,
        lines: &[
            (&["bass_drum_5_hit"], &[], &[4, 12, 15], &[]),
            (&["bass_drum_4_hit"], &[], &[3, 11, 14], &[]),
            (&["bass_drum_3_hit"], &[], &[2, 8, 13], &[]),
            (&["bass_drum_2_hit"], &[], &[1, 7, 9], &[12]),
            (&["bass_drum_1_hit"], &[], &[0, 6, 10], &[]),
        ],
    },
    // 行进多鼓：在四面鼓上来回扫
    Style {
        step: 0.25,
        steps: 16,
        times: 4,
        end: 4,
        need: 4,
        lines: &[
            (&["drum_1_hit"], &[], &[0, 8], &[1, 7]),
            (&["drum_2_hit"], &[], &[2, 10], &[6]),
            (&["drum_3_hit"], &[], &[3, 11], &[5]),
            (&["drum_4_hit"], &[], &[4, 12], &[]),
            (&["spock_1_hit"], &[], &[14], &[9, 15]),
            (&["drum_1_rim_shot"], &[], &[13], &[]),
        ],
    },
    // 行进镲
    Style {
        step: 0.5,
        steps: 8,
        times: 4,
        end: 1,
        need: 2,
        lines: &[
            (&["cymbals_1_crash", "cymbals_2_crash"], &["short"], &[0, 6], &[]),
            (&["cymbals_1_hito"], &[], &[2], &[3, 5, 7]),
            (&["cymbals_1_close"], &[], &[4], &[1]),
        ],
    },
    // 身体打击：跺、拍、打响指
    Style {
        step: 0.25,
        steps: 16,
        times: 4,
        end: 2,
        need: 2,
        lines: &[
            (&["stomp_l"], &["half"], &[0, 8], &[]),
            (&["hand_clap"], &[], &[4, 12], &[]),
            (&["stomp_r"], &["half"], &[3, 10], &[]),
            (&["chest_side_l", "chest"], &[], &[6], &[13]),
            (&["chest_side_r", "chest"], &[], &[7], &[14]),
            (&["snap_l"], &["pinky"], &[2], &[9]),
            (&["snap_r"], &["pinky"], &[11, 15], &[5]),
        ],
    },
    // 康加、邦戈：tumbao，响棒打 son clave
    Style {
        step: 0.25,
        steps: 32,
        times: 2,
        end: 2,
        need: 2,
        lines: &[
            (&["conga_high", "quinto", "conga"], &["mute", "tap"], &[12, 14, 28, 30], &[]),
            (&["conga_low", "tumba", "tumba"], &["mute", "tap"], &[22], &[23]),
            (&["conga_high_muted", "conga_mute", "conga_tap"], &[], &[4, 20], &[0, 2, 6, 8, 10, 16, 18, 24, 26]),
            (&["bongo_high"], &["muted"], &[0, 8, 16, 24], &[2, 4, 6, 10, 12, 18, 20, 22, 26, 28]),
            (&["bongo_low"], &["muted"], &[14, 30], &[]),
            (&["claves", "clap"], &[], &[0, 6, 12, 20, 24], &[]),
            (&["maracas", "shaker_large_down", "sleigh_bells"], &[], &[], &[0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30]),
        ],
    },
    // 箱鼓（和跟着它的小件）
    Style {
        step: 0.25,
        steps: 16,
        times: 4,
        end: 2,
        need: 2,
        lines: &[
            (&["cajon_center", "caj_n_flamenco_1", "hit_1"], &[], &[0, 7, 10], &[]),
            (&["cajon_edge", "caj_n_flamenco_2", "hit_5"], &[], &[4, 12], &[15]),
            (&["side", "bongo_hi"], &["_2"], &[], &[2, 3, 6, 9, 11, 14]),
            (&["maraca", "egg_shaker_fast", "tambourine"], &[], &[4, 12], &[0, 2, 6, 8, 10, 14]),
            (&["handclap", "hand_clap"], &[], &[12], &[]),
        ],
    },
    // 大中小三种手鼓一问一答
    Style {
        step: 0.25,
        steps: 16,
        times: 4,
        end: 2,
        need: 3,
        lines: &[
            (&["bass"], &["_"], &[0, 6, 8], &[]),
            (&["tenor_large"], &["_2"], &[4, 12], &[10]),
            (&["treble_small"], &["_2"], &[3, 14], &[1, 5, 7, 9, 11, 13]),
            (&["tenor_small"], &["_2"], &[15], &[2]),
        ],
    },
    // 口弦
    Style {
        step: 0.25,
        steps: 16,
        times: 4,
        end: 1,
        need: 3,
        lines: &[
            (&["twang_1"], &[], &[0, 8], &[6]),
            (&["twang_3"], &[], &[4, 12], &[10, 11]),
            (&["twang_5"], &[], &[14], &[3]),
            (&["twang_7"], &[], &[], &[2, 7, 15]),
        ],
    },
    // 卡巴萨：一来一回
    Style {
        step: 0.25,
        steps: 16,
        times: 4,
        end: 1,
        need: 2,
        lines: &[(&["fw"], &["_"], &[0, 4, 8, 12], &[2, 6, 10, 14]), (&["bw"], &["_"], &[], &[1, 3, 5, 7, 9, 11, 13, 15])],
    },
    // 只有踩镲
    Style {
        step: 0.25,
        steps: 16,
        times: 4,
        end: 1,
        need: 2,
        lines: &[
            (&["hat_20_open", "open"], &[], &[14], &[]),
            (&["hat_20_squash", "closed", "tight"], &[], &[0, 4, 8, 12], &[2, 3, 6, 10, 11]),
            (&["chik", "foot", "pedal"], &[], &[], &[15]),
        ],
    },
];

/// 打一段：四小节上下，结尾有个收。`take` 每次不一样，加的花、过门就不一样。
pub(crate) fn play(name: &str, pieces: &[Piece], take: u64) -> Vec<Hit> {
    let p = plain(pieces);
    let mut out: Vec<Hit> = Vec::new();
    let set = seat(&p, 36).is_some() && find(&p, &["snare", "clap"], &[]).is_some() && find(&p, &["hat"], &[]).is_some();
    if set {
        let name = name.to_lowercase();
        let base = groove(&name);
        let who = muser_core::grid::Drummer { base: base.into(), complexity: 0.35, intensity: 0.5, fill_every: None, crash: true, seed: None };
        let (swing, unit) =
            loop_library::load(base).ok().and_then(|l| l.humanize).map_or((50.0, 0.5), |h| (h.swing.unwrap_or(50.0), h.swing_unit.unwrap_or(0.5)));
        for n in drummer::expand(&who, 16.0, take.wrapping_add(1), None).unwrap_or_default() {
            let Some(key) = seat(&p, n.pitch) else { continue };
            // 摇摆：每一对里的后一个往后挪
            let late = ((n.start.0 / unit).round() as i64 % 2 == 1 && ((n.start.0 / unit).fract().abs() < 1e-6)) as u8 as f64 * (swing / 50.0 - 1.0) * unit;
            out.push((key, n.start.0 + late, n.length.0, f64::from(n.velocity)));
        }
        out.extend([seat(&p, 36), seat(&p, 49)].into_iter().flatten().map(|k| (k, 16.0, 1.5, 0.95)));
    } else {
        // 各种打法认的是原来的名字
        let of = |l: &Line| find(pieces, l.0, l.1);
        if let Some(s) = STYLES.iter().find(|s| s.lines[..s.need].iter().all(|l| of(l).is_some())) {
            for l in s.lines {
                let Some(key) = of(l) else { continue };
                for round in 0..s.times {
                    let mut hit = |n: u16, v: f64| out.push((key, f64::from(round * s.steps + n) * s.step, s.step, v));
                    l.2.iter().for_each(|n| hit(*n, 0.9));
                    l.3.iter().filter(|n| !l.2.contains(n)).for_each(|n| hit(*n, 0.5));
                }
            }
            let end = f64::from(s.steps * s.times) * s.step;
            out.extend(s.lines[..s.end].iter().filter_map(of).map(|k| (k, end, 1.5, 1.0)));
        } else if !pieces.is_empty() {
            // 认不出的：拣几件，低的打 3 + 3 + 2，别的往空里填
            let mut keys: Vec<u8> = pieces.iter().map(|x| x.1).collect();
            keys.sort_unstable();
            let at = |f: f64| keys[((keys.len() - 1) as f64 * f) as usize];
            for bar in 0..4 {
                for (f, on, v) in [(0.0, &[0, 6, 12][..], 0.9), (0.35, &[4, 10], 0.75), (0.7, &[3, 14], 0.65), (1.0, &[2, 8, 15], 0.5)] {
                    out.extend(on.iter().map(|n| (at(f), f64::from(bar * 16 + n) * 0.25, 0.25, v)));
                }
            }
            out.push((keys[0], 16.0, 1.5, 1.0));
        }
    }
    // 同一个键同一时刻只打一下（几个角色落到了同一件上）
    out.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)).then(b.3.total_cmp(&a.3)));
    out.dedup_by(|b, a| a.0 == b.0 && (a.1 - b.1).abs() < 0.02);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kit(names: &[(&str, u8)]) -> Vec<Piece> {
        names.iter().map(|(n, k)| (n.to_string(), *k)).collect()
    }

    #[test]
    fn a_drum_set_is_played_whatever_its_pieces_are_called() {
        let k = kit(&[
            ("kdrum_with_contact", 36),
            ("snare_rim", 37),
            ("snare", 38),
            ("hihat_closed_shank", 42),
            ("hihat_open", 60),
            ("tom3", 41),
            ("tom1", 47),
            ("crash_left_tip", 55),
        ]);
        let h = play("drs-kit", &k, 0);
        let at = |key: u8, beat: f64| h.iter().any(|x| x.0 == key && (x.1 - beat).abs() < 1e-6);
        // 底鼓在第一拍，军鼓在二、四拍，踩镲一直走，最后一下镲
        assert!(at(36, 0.0) && at(38, 1.0) && at(38, 3.0) && at(42, 0.5) && at(55, 16.0) && at(36, 16.0));
        assert_ne!(h, play("drs-kit", &k, 1));
        let old = pieces("drums.cr78");
        assert!(play("drums.cr78", &old, 0).iter().all(|h| instrument::drum_kit_keys("drums.cr78").unwrap().contains(&h.0)));
        assert!(!play("drums.808", &pieces("drums.808"), 0).is_empty() && pieces("piano.grand").is_empty());
    }

    #[test]
    fn other_percussion_has_its_own_way() {
        let l = play("luogu", &kit(&[("bangu", 40), ("daluo", 49), ("xiaoluo", 52), ("naobo", 57)]), 0);
        // 大 台 仓：板鼓，小锣，三件一起
        assert_eq!(l.iter().take(5).map(|h| (h.0, h.1)).collect::<Vec<_>>(), [(40, 0.0), (52, 0.5), (40, 1.0), (49, 1.0), (52, 1.0)]);
        let odd = play("x", &kit(&[("a", 60), ("b", 62)]), 0);
        assert!(odd.len() > 20 && odd.iter().all(|h| h.0 == 60 || h.0 == 62));
        // 每一步都在这一轮里面
        assert!(STYLES
            .iter()
            .all(|s| s.need <= s.lines.len() && s.end <= s.lines.len() && s.lines.iter().all(|l| l.2.iter().chain(l.3).all(|n| *n < s.steps))));
    }
}
