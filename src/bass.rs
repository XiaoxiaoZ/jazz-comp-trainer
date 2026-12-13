//! Bass 线生成：walking（每拍一个音）或 2-feel（每两拍一个音）。
//!
//! 规则：
//! - 每个和弦的第一拍弹根音（有斜线低音就弹低音），八度选离上一个音最近的
//! - 和弦的最后一拍用"接近音"引向下一个和弦的根音：半音从下/从上、下一个和弦的五度、或音阶级进
//! - 中间几拍从和弦音（优先）和音阶音里挑，朝下一个根音的方向走
//! - 同一个 seed 结果固定，换 seed 就换一条线

use crate::chart::Chart;
use crate::theory::{Pc, Scale, ScaleBook};

/// 低音提琴常用的音域：E1–G3。
pub const LOW: u8 = 28;
pub const HIGH: u8 = 55;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feel {
    Walking,
    TwoFeel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BassNote {
    /// 从曲首算起的拍
    pub beat: f64,
    pub dur: f64,
    pub note: u8,
    pub vel: u8,
}

/// 小而够用的伪随机数（xorshift64*）。
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// 0..n
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    /// 按权重挑一个下标。
    pub fn weighted(&mut self, w: &[u32]) -> usize {
        let total: u32 = w.iter().sum();
        let mut r = self.below(total as u64) as u32;
        for (i, &x) in w.iter().enumerate() {
            if r < x {
                return i;
            }
            r -= x;
        }
        w.len() - 1
    }
}

/// 离 `near` 最近的、音级为 pc 的音，限制在音域内。
fn nearest(pc: Pc, near: u8) -> u8 {
    let mut best = None;
    let mut n = LOW + (pc + 12 - LOW % 12) % 12;
    while n <= HIGH {
        let d = (n as i32 - near as i32).abs();
        if best.map(|(bd, _)| d < bd).unwrap_or(true) {
            best = Some((d, n));
        }
        n += 12;
    }
    best.map(|(_, n)| n).unwrap_or(LOW)
}

fn in_range(n: i32) -> bool {
    (LOW as i32..=HIGH as i32).contains(&n)
}

/// 和弦最后一拍：引向下一个根音的接近音。目标在音域内的几个八度都考虑，离上一个音近的优先。
fn approach(rng: &mut Rng, prev: u8, next_root: Pc, scale_next: &[Pc]) -> u8 {
    let mut opts: Vec<(i32, u32)> = Vec::new();
    let mut t = (LOW + (next_root + 12 - LOW % 12) % 12) as i32;
    while t <= HIGH as i32 {
        // 候选：半音下、半音上、下一个和弦的五度（上方五度或下方四度）、音阶级进（上下）
        let in_scale = |n: &i32| scale_next.contains(&(n.rem_euclid(12) as u8));
        let step_below = (1..=2).map(|d| t - d).find(in_scale).unwrap_or(t - 1);
        let step_above = (1..=2).map(|d| t + d).find(in_scale).unwrap_or(t + 1);
        for (n, w) in [(t - 1, 35), (t + 1, 25), (t + 7, 10), (t - 5, 10), (step_below, 10), (step_above, 10)] {
            let d = (n - prev as i32).abs() as u32;
            if in_range(n) && n != prev as i32 && d <= 9 {
                opts.push((n, w * 12 / (3 + d)));
            }
        }
        t += 12;
    }
    if opts.is_empty() {
        // 极端情况（上一个音在音域边缘）：直接用离上一个音最近的目标根音
        return nearest(next_root, prev);
    }
    let w: Vec<u32> = opts.iter().map(|o| o.1.max(1)).collect();
    opts[rng.weighted(&w)].0 as u8
}

/// 中间拍：从和弦音/音阶音里挑一个，朝 target 方向，不和上一个音重复。
fn passing(rng: &mut Rng, prev: u8, target: u8, root: Pc, chord_pcs: &[Pc], scale: &Scale) -> u8 {
    let scale_pcs = scale.pcs(root);
    let dir = (target as i32 - prev as i32).signum();
    let mut cands: Vec<(u8, u32)> = Vec::new();
    for d in -7i32..=7 {
        let n = prev as i32 + d;
        if d == 0 || !in_range(n) {
            continue;
        }
        let pc = n.rem_euclid(12) as u8;
        let mut w = if chord_pcs.contains(&pc) {
            6
        } else if scale_pcs.contains(&pc) {
            2
        } else {
            continue;
        };
        if d.signum() == dir || dir == 0 {
            w *= 3;
        }
        if d.abs() <= 4 {
            w *= 2; // 偏好级进和小跳
        }
        if !(33..=50).contains(&n) {
            w = (w / 4).max(1); // 偏好舒适音区 A1–D3
        }
        cands.push((n as u8, w));
    }
    if cands.is_empty() {
        return prev;
    }
    let w: Vec<u32> = cands.iter().map(|c| c.1).collect();
    cands[rng.weighted(&w)].0
}

/// pass：第几遍（从 0 起），决定多选的音阶轮到哪一个。
pub fn generate(chart: &Chart, book: &ScaleBook, feel: Feel, seed: u64, pass: u32) -> Vec<BassNote> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::new();
    let n = chart.entries.len();
    let mut prev: u8 = 40; // E2 附近起步
    let scale_of = |i: usize| -> &Scale {
        chart.scale_name(book, i, pass).and_then(|s| book.get(s)).unwrap_or(&book.scales[0])
    };
    for i in 0..n {
        let e = &chart.entries[i];
        let next = &chart.entries[(i + 1) % n]; // 循环播放：最后一个接回第一个
        let root = e.chord.bass.unwrap_or(e.chord.root);
        let next_root = next.chord.bass.unwrap_or(next.chord.root);
        let scale = scale_of(i);
        let next_scale = scale_of((i + 1) % n).pcs(next.chord.root);
        let chord_pcs = e.chord.tone_pcs();
        let step = match feel {
            Feel::Walking => 1.0,
            Feel::TwoFeel => 2.0,
        };
        let count = ((e.beats / step).round() as usize).max(1);
        let dur = e.beats / count as f64;
        let first = nearest(root, prev);
        // 先定下一个和弦第一拍的音高（离本和弦根音最近），中间拍朝它走
        let target = nearest(next_root, first);
        for j in 0..count {
            let note = if j == 0 {
                first
            } else if j == count - 1 {
                match feel {
                    Feel::Walking => approach(&mut rng, prev, next_root, &next_scale),
                    // 2-feel 的第二个音：多数时候五度，有时接近音
                    Feel::TwoFeel if rng.below(3) == 0 => approach(&mut rng, prev, next_root, &next_scale),
                    Feel::TwoFeel => {
                        let fifth = (e.chord.root + 7) % 12;
                        let f = if chord_pcs.contains(&fifth) { fifth } else { chord_pcs[chord_pcs.len() / 2] };
                        nearest(f, prev)
                    }
                }
            } else {
                passing(&mut rng, prev, target, e.chord.root, &chord_pcs, scale)
            };
            let beat = e.start + j as f64 * dur;
            let strong = (beat.round() as i64) % 2 == 1; // 2、4 拍稍重
            let vel = if strong { 98 } else { 90 } - rng.below(8) as u8;
            out.push(BassNote { beat, dur: dur * 0.92, note, vel });
            prev = note;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::parse_chart;

    const SONG: &str = "key: C\nDm7 | G7 | Cmaj7 | A7alt | Dm7 G7 | Em7 A7 | Dm7 : 8 | G7sus4 | C6 |";

    fn setup() -> (Chart, ScaleBook) {
        let book = ScaleBook::default();
        (parse_chart(SONG, &book).unwrap(), book)
    }

    #[test]
    fn roots_on_chord_changes_and_range() {
        let (c, book) = setup();
        for seed in 0..50 {
            let line = generate(&c, &book, Feel::Walking, seed, 0);
            assert_eq!(line.len() as f64, c.total_beats());
            for n in &line {
                assert!((LOW..=HIGH).contains(&n.note), "seed {seed}: {n:?}");
            }
            for e in &c.entries {
                let first = line.iter().find(|n| n.beat == e.start).unwrap();
                assert_eq!(first.note % 12, e.chord.root, "seed {seed} at {}", e.start);
            }
        }
    }

    #[test]
    fn last_beat_approaches_the_next_root() {
        let (c, book) = setup();
        for seed in 0..50 {
            let line = generate(&c, &book, Feel::Walking, seed, 0);
            for w in line.windows(2) {
                let changes = c.entries.iter().any(|e| e.start == w[1].beat);
                if changes && w[0].beat + 1.0 == w[1].beat {
                    let d = (w[1].note as i32 - w[0].note as i32).abs();
                    // 2 拍的和弦第一拍本身就是前一个接近音的目标；只检查真正的"最后一拍"
                    assert!(matches!(d, 0..=2 | 5 | 7), "seed {seed}: {:?} -> {:?}", w[0], w[1]);
                }
            }
        }
    }

    #[test]
    fn middle_beats_stay_in_the_scale() {
        let (c, book) = setup();
        let line = generate(&c, &book, Feel::Walking, 7, 0);
        for (i, e) in c.entries.iter().enumerate() {
            let s = book.get(c.scale_name(&book, i, 0).unwrap()).unwrap();
            let pcs = s.pcs(e.chord.root);
            for n in line.iter().filter(|n| n.beat > e.start && n.beat < e.start + e.beats - 1.0) {
                assert!(pcs.contains(&(n.note % 12)), "{} {:?}", e.chord.symbol, n);
            }
        }
    }

    #[test]
    fn no_big_leaps() {
        let (c, book) = setup();
        for seed in 0..100 {
            let line = generate(&c, &book, Feel::Walking, seed, 0);
            for w in line.windows(2) {
                let d = (w[1].note as i32 - w[0].note as i32).abs();
                assert!(d <= 9, "seed {seed}: {:?} -> {:?}", w[0], w[1]);
            }
        }
    }

    #[test]
    fn deterministic_and_two_feel() {
        let (c, book) = setup();
        assert_eq!(generate(&c, &book, Feel::Walking, 3, 0), generate(&c, &book, Feel::Walking, 3, 0));
        assert_ne!(generate(&c, &book, Feel::Walking, 3, 0), generate(&c, &book, Feel::Walking, 4, 0));
        let two = generate(&c, &book, Feel::TwoFeel, 1, 0);
        assert_eq!(two.len() as f64, c.total_beats() / 2.0);
    }
}
