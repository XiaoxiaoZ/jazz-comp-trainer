//! 编排：把和弦谱变成一串带时间的音符事件（鼓、bass、钢琴伴奏、节拍器、预备拍）。
//! 时间先按"直拍"算，最后统一套 swing。

use crate::bass::{self, Feel, Rng};
use crate::chart::Chart;
use crate::theory::ScaleBook;
use crate::voicing;

/// GM 通道：0 钢琴伴奏，1 低音提琴，9 鼓（内置合成器，不经过任何外部琴）。
pub const CH_COMP: u8 = 0;
pub const CH_BASS: u8 = 1;
pub const CH_DRUMS: u8 = 9;
pub const PROG_PIANO: u8 = 0;
pub const PROG_BASS: u8 = 32; // Acoustic Bass

// GM 鼓键位
const KICK: u8 = 36;
const SNARE: u8 = 38;
const SIDE_STICK: u8 = 37;
const HAT_PEDAL: u8 = 44;
const RIDE: u8 = 51;
const WOOD_HI: u8 = 76;
const WOOD_LO: u8 = 77;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Off,
    /// 只在 2、4 拍
    TwoFour,
    /// 每拍，第 1 拍重音
    All,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub drums: bool,
    pub bass: Option<Feel>,
    pub comp: bool,
    pub click: Click,
    /// 预备拍小节数
    pub count_in_bars: u32,
    /// 播放几遍
    pub choruses: u32,
    pub seed: u64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            drums: true,
            bass: Some(Feel::Walking),
            comp: true,
            click: Click::TwoFour,
            count_in_bars: 1,
            choruses: 3,
            seed: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// 拍（直拍时间，从预备拍开头算）
    pub beat: f64,
    pub dur: f64,
    pub ch: u8,
    pub key: u8,
    pub vel: u8,
}

/// 直拍位置 → swing 后的位置：每拍的前半拍拉长成 `swing`，后半拍缩短。
pub fn swing_beat(b: f64, swing: f64) -> f64 {
    let whole = b.floor();
    let f = b - whole;
    whole + if f < 0.5 { f * 2.0 * swing } else { swing + (f - 0.5) * 2.0 * (1.0 - swing) }
}

fn drums_bar(out: &mut Vec<Note>, rng: &mut Rng, start: f64, bpb: u32) {
    let hit = |out: &mut Vec<Note>, b: f64, key: u8, vel: u8| {
        out.push(Note { beat: start + b, dur: 0.25, ch: CH_DRUMS, key, vel });
    };
    for i in 0..bpb {
        let b = i as f64;
        let backbeat = i % 2 == 1;
        // ride：每拍，2、4 拍后面加一个 swing 八分
        hit(out, b, RIDE, if backbeat { 112 } else { 100 } - rng.below(8) as u8);
        if backbeat {
            hit(out, b + 0.5, RIDE, 84 - rng.below(10) as u8);
            hit(out, b, HAT_PEDAL, 96);
        }
        // 底鼓轻轻每拍"羽毛"一下
        hit(out, b, KICK, 34 + rng.below(8) as u8);
    }
    // 军鼓 comping：每小节 0–2 下，落在反拍
    for _ in 0..rng.below(3) {
        let b = rng.below(bpb as u64) as f64 + 0.5;
        hit(out, b, SNARE, 50 + rng.below(25) as u8);
    }
}

/// 一个和弦占的这一段里，钢琴伴奏的节奏型（相对起点的拍, 时值）。
fn comp_rhythm(rng: &mut Rng, beats: f64) -> Vec<(f64, f64)> {
    if beats >= 4.0 {
        let patterns: [&[(f64, f64)]; 5] = [
            &[(0.0, 1.2), (1.5, 0.4)],            // Charleston
            &[(0.0, 0.9)],
            &[(0.5, 0.4), (2.5, 0.9)],
            &[(1.5, 0.4), (3.5, 0.9)],
            &[(0.0, 0.4), (2.0, 0.4), (3.5, 0.6)],
        ];
        patterns[rng.below(patterns.len() as u64) as usize].to_vec()
    } else {
        let patterns: [&[(f64, f64)]; 3] = [&[(0.0, 0.9)], &[(0.5, 0.4)], &[(0.0, 0.4), (1.5, 0.4)]];
        patterns[rng.below(patterns.len() as u64) as usize]
            .iter()
            .copied()
            .filter(|(b, _)| *b < beats)
            .collect()
    }
}

/// 生成整首（预备拍 + N 遍）的音符，按开始拍排序。返回 (音符, 总拍数)。
pub fn arrange(chart: &Chart, book: &ScaleBook, opt: &Options) -> (Vec<Note>, f64) {
    let bpb = chart.beats_per_bar;
    let mut rng = Rng::new(opt.seed ^ 0xD7);
    let mut out = Vec::new();
    let intro = (opt.count_in_bars * bpb) as f64;
    // 预备拍：每拍侧击 + 第一拍木鱼重音
    for i in 0..opt.count_in_bars * bpb {
        out.push(Note { beat: i as f64, dur: 0.25, ch: CH_DRUMS, key: SIDE_STICK, vel: 80 });
        if i % bpb == 0 {
            out.push(Note { beat: i as f64, dur: 0.25, ch: CH_DRUMS, key: WOOD_LO, vel: 90 });
        }
    }
    let total = chart.total_beats();
    for pass in 0..opt.choruses {
        let t0 = intro + pass as f64 * total;
        if opt.drums {
            let bars = (total / bpb as f64).ceil() as u32;
            for k in 0..bars {
                drums_bar(&mut out, &mut rng, t0 + (k * bpb) as f64, bpb);
            }
        }
        if let Some(feel) = opt.bass {
            for n in bass::generate(chart, book, feel, opt.seed.wrapping_add(pass as u64), 0) {
                out.push(Note { beat: t0 + n.beat, dur: n.dur, ch: CH_BASS, key: n.note, vel: n.vel });
            }
        }
        if opt.comp {
            for (i, e) in chart.entries.iter().enumerate() {
                let scale = chart.scale_name(book, i, 0).and_then(|s| book.get(s)).unwrap_or(&book.scales[0]);
                let kind = chart.voicing_of(i, 0);
                let notes = voicing::realize(book, &e.chord, scale, kind, 52);
                // 长和弦每小节一个节奏型
                let mut s = 0.0;
                while s < e.beats {
                    let seg = (e.beats - s).min(bpb as f64);
                    for (b, d) in comp_rhythm(&mut rng, seg) {
                        let vel = 58 + rng.below(14) as u8;
                        for &k in &notes {
                            out.push(Note { beat: t0 + e.start + s + b, dur: d, ch: CH_COMP, key: k, vel });
                        }
                    }
                    s += bpb as f64;
                }
            }
        }
    }
    let end = intro + opt.choruses as f64 * total;
    // 节拍器：预备拍之后
    if opt.click != Click::Off {
        let mut b = intro;
        while b < end {
            let i = ((b - intro).round() as u32) % bpb;
            match opt.click {
                Click::TwoFour if i % 2 == 1 => out.push(Note { beat: b, dur: 0.2, ch: CH_DRUMS, key: WOOD_HI, vel: 95 }),
                Click::All => out.push(Note {
                    beat: b,
                    dur: 0.2,
                    ch: CH_DRUMS,
                    key: if i == 0 { WOOD_LO } else { WOOD_HI },
                    vel: if i == 0 { 100 } else { 80 },
                }),
                _ => {}
            }
            b += 1.0;
        }
    }
    out.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    (out, end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::parse_chart;

    #[test]
    fn swing_mapping() {
        assert_eq!(swing_beat(2.0, 0.6), 2.0);
        assert!((swing_beat(2.5, 0.6) - 2.6).abs() < 1e-9);
        assert!((swing_beat(2.25, 0.6) - 2.3).abs() < 1e-9);
        assert!((swing_beat(2.75, 0.6) - 2.8).abs() < 1e-9);
        assert_eq!(swing_beat(1.5, 0.5), 1.5); // 0.5 = 平直
    }

    fn song() -> (Chart, ScaleBook) {
        let book = ScaleBook::default();
        (parse_chart("tempo: 140\nDm7 | G7 | Cmaj7 | % |", &book).unwrap(), book)
    }

    #[test]
    fn click_on_two_and_four_only() {
        let (c, book) = song();
        let opt = Options { drums: false, bass: None, comp: false, click: Click::TwoFour, choruses: 2, ..Default::default() };
        let (notes, end) = arrange(&c, &book, &opt);
        assert_eq!(end, 4.0 + 32.0);
        let clicks: Vec<f64> = notes.iter().filter(|n| n.key == WOOD_HI).map(|n| n.beat).collect();
        assert_eq!(clicks.len(), 16); // 8 小节 × 2
        assert!(clicks.iter().all(|b| ((b - 4.0) as u32) % 2 == 1), "{clicks:?}");
        // 预备拍 4 下侧击
        assert_eq!(notes.iter().filter(|n| n.key == SIDE_STICK).count(), 4);
    }

    #[test]
    fn everything_lands_inside_the_song() {
        let (c, book) = song();
        let (notes, end) = arrange(&c, &book, &Options::default());
        assert!(notes.iter().all(|n| n.beat >= 0.0 && n.beat < end));
        assert!(notes.windows(2).all(|w| w[0].beat <= w[1].beat));
        // bass 每拍一个，三遍
        assert_eq!(notes.iter().filter(|n| n.ch == CH_BASS).count(), 48);
        // 第一遍 Dm7 的伴奏音都是 Dm7 的 rootless A（F A C E）
        let comp: Vec<u8> = notes.iter().filter(|n| n.ch == CH_COMP && n.beat < 8.0).map(|n| n.key % 12).collect();
        assert!(!comp.is_empty() && comp.iter().all(|k| [5, 9, 0, 4].contains(k)), "{comp:?}");
    }
}

/// 找音色库：环境变量 JCT_SOUNDFONT，否则当前目录或程序旁边的 assets/GeneralUser-GS.sf2。
pub fn find_soundfont() -> Result<String, String> {
    if let Ok(p) = std::env::var("JCT_SOUNDFONT") {
        return Ok(p);
    }
    let mut tries = vec![std::path::PathBuf::from("assets/GeneralUser-GS.sf2")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            tries.push(d.join("assets/GeneralUser-GS.sf2"));
        }
    }
    tries
        .into_iter()
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
        .ok_or_else(|| tr!("找不到音色库 assets/GeneralUser-GS.sf2（或设环境变量 JCT_SOUNDFONT）", "SoundFont assets/GeneralUser-GS.sf2 not found (or set the JCT_SOUNDFONT environment variable)").into())
}

/// 命令行播放：jazz-comp-trainer play <谱> [--click 24|all|off] [--2feel] [--no-drums] [--no-bass] [--no-comp]
///                                        [--choruses N] [--tempo N] [--seed N] [--wav 输出.wav]
pub fn play_cmd(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    use crate::chart::parse_chart;
    use std::io::Write as _;

    let path = args.first().ok_or(tr!("用法：jazz-comp-trainer play <和弦谱文件> [选项]", "usage: jazz-comp-trainer play <chart file> [options]"))?;
    let book = ScaleBook::with_user_files()?;
    let mut chart = parse_chart(&std::fs::read_to_string(path)?, &book)?;
    let mut opt = Options::default();
    let mut wav: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        let val = |i: usize| args.get(i + 1).ok_or(trf!("{} 后面要跟一个值", "{} needs a value", args[i]));
        match args[i].as_str() {
            "--click" => {
                opt.click = match val(i)?.as_str() {
                    "24" => Click::TwoFour,
                    "all" => Click::All,
                    "off" => Click::Off,
                    v => return Err(trf!("--click 只能是 24 / all / off，不是 {v}", "--click must be 24 / all / off, not {v}").into()),
                };
                i += 1;
            }
            "--2feel" => opt.bass = Some(Feel::TwoFeel),
            "--no-drums" => opt.drums = false,
            "--no-bass" => opt.bass = None,
            "--no-comp" => opt.comp = false,
            "--choruses" => { opt.choruses = val(i)?.parse()?; i += 1; }
            "--tempo" => { chart.tempo = val(i)?.parse()?; i += 1; }
            "--seed" => { opt.seed = val(i)?.parse()?; i += 1; }
            "--wav" => { wav = Some(val(i)?.clone()); i += 1; }
            a => return Err(trf!("不认识的选项 {a}", "unknown option {a}").into()),
        }
        i += 1;
    }
    let sf = crate::audio::load_soundfont(&find_soundfont()?)?;
    let (notes, end) = arrange(&chart, &book, &opt);
    if let Some(wav) = &wav {
        let (secs, peak) = crate::audio::render_wav(&sf, &notes, end, chart.tempo, chart.swing, wav)?;
        tprintln!("已渲染 {wav}：{secs:.1} 秒，峰值 {peak:.2}", "Rendered {wav}: {secs:.1} s, peak {peak:.2}");
        return Ok(());
    }
    tprintln!(
        "{}  {} BPM  swing {}  共 {} 遍（按回车停止）",
        "{}  {} BPM  swing {}  {} choruses (press Enter to stop)",
        if chart.title.is_empty() { path.as_str() } else { &chart.title },
        chart.tempo,
        chart.swing,
        opt.choruses
    );
    let pb = crate::audio::play(&sf, &notes, end, chart.tempo, chart.swing)?;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let s2 = stop.clone();
    std::thread::spawn(move || {
        let mut l = String::new();
        // 只有真的按了回车才停；输入流关闭（读到 0 字节）不算
        if matches!(std::io::stdin().read_line(&mut l), Ok(n) if n > 0) {
            s2.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    let intro = (opt.count_in_bars * chart.beats_per_bar) as f64;
    let mut shown = usize::MAX;
    while !pb.finished() && !stop.load(std::sync::atomic::Ordering::Relaxed) {
        let b = pb.beat();
        if b < intro {
            if shown != usize::MAX - 1 {
                tprintln!("预备拍……", "Count-in…");
                shown = usize::MAX - 1;
            }
        } else if b < end {
            let pos = b - intro;
            if let Some(k) = chart.index_at(pos) {
                if k != shown {
                    shown = k;
                    let e = &chart.entries[k];
                    let n = &chart.entries[(k + 1) % chart.entries.len()];
                    let chorus = (pos / chart.total_beats()).floor() as u32 + 1;
                    let bar = (e.start / chart.beats_per_bar as f64).floor() as u32 + 1;
                    tprint!(
                        "\r第{chorus}遍 第{bar:>2}小节  {:<10} {:<16} → {:<10}        ",
                        "\rchorus {chorus} bar {bar:>2}  {:<10} {:<16} → {:<10}        ",
                        e.chord.symbol,
                        chart.scale_name(&book, k, 0).unwrap_or(""),
                        n.chord.symbol
                    );
                    let _ = std::io::stdout().flush();
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = pb.swing();
    tprintln!("\n结束。", "\nDone.");
    Ok(())
}
