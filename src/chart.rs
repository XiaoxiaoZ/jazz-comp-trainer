//! 和弦谱：文本格式解析成时间轴。
//!
//! ```text
//! # 注释
//! title: Autumn practice
//! key: C   tempo: 140   swing: 0.6   time: 4
//! Dm7 : dorian : 4 | G7 : altered : 4 | Cmaj7 : lydian : 8
//! Dm7 G7 | Cmaj7 | % |
//! ```
//! - 头部字段可以写在一行或多行：key、tempo（BPM）、swing（第一个八分音符占一拍的比例，0.5 = 平直，0.67 ≈ 三连音）、time（每小节拍数）、title。
//! - 每个 `|` 之间是一小节。小节里可以写一个和弦 `和弦 : 音阶 : 拍数`（音阶、拍数都可省），
//!   也可以写几个和弦用空格分开，平分这一小节，如 `Dm7 G7`。
//! - `%` 重复上一小节。音阶不写就用推荐的第一个（以后在界面里可以改选）。

use crate::theory::{note_name, parse_chord, parse_note, Chord, Pc, ScaleBook};
use crate::voicing::{self, Kind};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub chord: Chord,
    /// 选定的音阶（可多个，每遍轮换）；空表示用推荐的第一个。
    pub scales: Vec<String>,
    /// 选定的 voicing（可多个，每遍轮换）；空表示用推荐的第一个。
    pub voicings: Vec<Kind>,
    /// 从曲首算起的起始拍。
    pub start: f64,
    pub beats: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    pub title: String,
    pub key: Pc,
    pub tempo: f64,
    pub swing: f64,
    pub beats_per_bar: u32,
    pub entries: Vec<Entry>,
}

impl Chart {
    pub fn total_beats(&self) -> f64 {
        self.entries.last().map(|e| e.start + e.beats).unwrap_or(0.0)
    }

    /// 某一拍（循环播放时取模）上的和弦序号。
    pub fn index_at(&self, beat: f64) -> Option<usize> {
        let total = self.total_beats();
        if total <= 0.0 {
            return None;
        }
        let b = beat.rem_euclid(total);
        self.entries.iter().position(|e| b >= e.start && b < e.start + e.beats)
    }

    /// 这个和弦轮换用的 voicing：选定的，否则推荐的第一个。
    pub fn voicings_of(&self, i: usize) -> Vec<Kind> {
        let e = &self.entries[i];
        if e.voicings.is_empty() {
            vec![voicing::options(&e.chord)[0]]
        } else {
            e.voicings.clone()
        }
    }

    /// 第 pass 遍（从 0 起）用的 voicing。
    pub fn voicing_of(&self, i: usize, pass: u32) -> Kind {
        let v = self.voicings_of(i);
        v[pass as usize % v.len()]
    }

    /// 写回文本格式（每个和弦都写成 `和弦 : 音阶 : 拍数 : voicing`，选了的才写），能被 parse_chart 读回。
    pub fn to_text(&self, book: &ScaleBook) -> String {
        let mut out = String::new();
        if !self.title.is_empty() {
            out += &format!("title: {}\n", self.title);
        }
        out += &format!(
            "key: {}   tempo: {}   swing: {}   time: {}\n",
            note_name(self.key, true),
            self.tempo,
            self.swing,
            self.beats_per_bar
        );
        let mut beats_in_line = 0.0;
        let line_beats = 4.0 * self.beats_per_bar as f64;
        let mut line = Vec::new();
        for e in &self.entries {
            let mut cell = e.chord.symbol.clone();
            if !e.scales.is_empty() {
                cell += &format!(" : {}", e.scales.join(", "));
            }
            cell += &format!(" : {}", e.beats);
            if !e.voicings.is_empty() {
                let keys: Vec<String> = e.voicings.iter().map(|k| k.key_in(book)).collect();
                cell += &format!(" : {}", keys.join(", "));
            }
            line.push(cell);
            beats_in_line += e.beats;
            if beats_in_line >= line_beats {
                out += &format!("{} |\n", line.join(" | "));
                line.clear();
                beats_in_line = 0.0;
            }
        }
        if !line.is_empty() {
            out += &format!("{} |\n", line.join(" | "));
        }
        out
    }

    /// 这个和弦轮换用的音阶名：选定的，否则推荐的第一个。
    pub fn scales_of<'a>(&'a self, book: &'a ScaleBook, i: usize) -> Vec<&'a str> {
        let e = &self.entries[i];
        if e.scales.is_empty() {
            book.candidates(&e.chord).first().map(|s| vec![s.name.as_str()]).unwrap_or_default()
        } else {
            e.scales.iter().map(String::as_str).collect()
        }
    }

    /// 第 pass 遍（从 0 起）用的音阶名。
    pub fn scale_name<'a>(&'a self, book: &'a ScaleBook, i: usize, pass: u32) -> Option<&'a str> {
        let v = self.scales_of(book, i);
        if v.is_empty() {
            None
        } else {
            Some(v[pass as usize % v.len()])
        }
    }
}

fn header(chart: &mut Chart, line: &str) -> Result<(), String> {
    // 形如 "key: C   tempo: 140" —— 按 "名字:" 切开
    let mut rest = line.trim();
    while !rest.is_empty() {
        let (name, after) = rest.split_once(':').ok_or(trf!("看不懂头部 {rest:?}", "cannot read header {rest:?}"))?;
        let name = name.trim().to_lowercase();
        let after = after.trim_start();
        let (value, next) = if name == "title" {
            (after, "")
        } else {
            match after.find(char::is_whitespace) {
                Some(i) => (&after[..i], after[i..].trim_start()),
                None => (after, ""),
            }
        };
        let num = |v: &str| v.parse::<f64>().map_err(|_| trf!("{name} 的值 {v:?} 不是数字", "value {v:?} of {name} is not a number"));
        match name.as_str() {
            "title" => chart.title = value.trim().to_string(),
            "key" => {
                chart.key = match parse_note(value) {
                    Some((pc, n)) if value[n..].is_empty() || value[n..] == *"m" => pc,
                    _ => return Err(trf!("调 {value:?} 看不懂", "cannot read key {value:?}")),
                }
            }
            "tempo" => {
                let t = num(value)?;
                if !(20.0..=400.0).contains(&t) {
                    return Err(trf!("tempo {t} 超出 20–400", "tempo {t} is outside 20–400"));
                }
                chart.tempo = t;
            }
            "swing" => {
                let s = num(value)?;
                if !(0.5..=0.8).contains(&s) {
                    return Err(trf!("swing {s} 超出 0.5–0.8", "swing {s} is outside 0.5–0.8"));
                }
                chart.swing = s;
            }
            "time" => {
                let t = num(value)? as u32;
                if !(2..=12).contains(&t) {
                    return Err(trf!("time {t} 超出 2–12", "time {t} is outside 2–12"));
                }
                chart.beats_per_bar = t;
            }
            _ => return Err(trf!("不认识的头部字段 {name:?}", "unknown header field {name:?}")),
        }
        rest = next;
    }
    Ok(())
}

fn is_header(line: &str) -> bool {
    let l = line.trim_start().to_lowercase();
    ["key:", "tempo:", "swing:", "time:", "title:"].iter().any(|h| l.starts_with(h))
}

/// 注释：行首的 `#`，或前面是空白、后面是空白/行尾的 `#`。和弦里的 `#`（F#、#11）不算。
fn strip_comment(line: &str) -> &str {
    let b = line.as_bytes();
    for (i, &c) in b.iter().enumerate() {
        if c == b'#' {
            let before_ok = line[..i].trim().is_empty() || b[i - 1].is_ascii_whitespace();
            let after_ok = i + 1 == b.len() || b[i + 1].is_ascii_whitespace();
            if line[..i].trim().is_empty() || (before_ok && after_ok) {
                return &line[..i];
            }
        }
    }
    line
}

pub fn parse_chart(text: &str, book: &ScaleBook) -> Result<Chart, String> {
    // Windows 记事本 / PowerShell 存的 UTF-8 会带 BOM
    let text = text.trim_start_matches('\u{feff}');
    let mut chart = Chart {
        title: String::new(),
        key: 0,
        tempo: 120.0,
        swing: 0.62,
        beats_per_bar: 4,
        entries: Vec::new(),
    };
    type Cell = (Chord, Vec<String>, Option<f64>, Vec<Kind>);
    let mut bars: Vec<Vec<Cell>> = Vec::new();
    for (ln, raw) in text.lines().enumerate() {
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        let at = |e: String| trf!("第 {} 行：{e}", "line {}: {e}", ln + 1);
        if is_header(line) {
            header(&mut chart, line).map_err(at)?;
            continue;
        }
        for cell in line.split('|') {
            let cell = cell.trim();
            if cell.is_empty() {
                continue;
            }
            if cell == "%" {
                let prev = bars.last().cloned().ok_or_else(|| at(tr!("% 前面没有小节", "% with no bar before it").into()))?;
                bars.push(prev);
                continue;
            }
            if cell.contains(':') {
                let parts: Vec<_> = cell.split(':').map(str::trim).collect();
                if parts.len() > 4 {
                    return Err(at(trf!("{cell:?}：最多写 和弦 : 音阶 : 拍数 : voicing", "{cell:?}: at most chord : scales : beats : voicings")));
                }
                let chord = parse_chord(parts[0]).map_err(at)?;
                let mut scale: Vec<String> = Vec::new();
                let mut beats = None;
                let mut kind: Vec<Kind> = Vec::new();
                // 每一栏可以用逗号写多个（音阶或 voicing），每遍轮换
                for p in parts[1..].iter().flat_map(|f| f.split(',')).map(str::trim) {
                    if p.is_empty() {
                        continue;
                    }
                    if let Ok(b) = p.parse::<f64>() {
                        if b <= 0.0 {
                            return Err(at(trf!("拍数 {b} 必须大于 0", "beat count {b} must be greater than 0")));
                        }
                        beats = Some(b);
                    } else if let Some(k) = Kind::from_key(p) {
                        if !voicing::options(&chord).contains(&k) {
                            return Err(at(trf!("{} 不能用 voicing {p}", "{} cannot use voicing {p}", chord.symbol)));
                        }
                        if !kind.contains(&k) {
                            kind.push(k);
                        }
                    } else if let Some(i) = book.voicing_index(p) {
                        if !kind.contains(&Kind::Custom(i)) {
                            kind.push(Kind::Custom(i));
                        }
                    } else {
                        let s = book.get(p).ok_or_else(|| {
                            let names: Vec<_> = book.candidates(&chord).iter().map(|s| s.name.clone()).collect();
                            at(trf!("没有音阶 {p:?}；{} 可选：{}", "no scale {p:?}; {} can use: {}", chord.symbol, names.join("、")))
                        })?;
                        if !scale.contains(&s.name) {
                            scale.push(s.name.clone());
                        }
                    }
                }
                bars.push(vec![(chord, scale, beats, kind)]);
            } else {
                let mut bar = Vec::new();
                for sym in cell.split_whitespace() {
                    bar.push((parse_chord(sym).map_err(at)?, Vec::new(), None, Vec::new()));
                }
                bars.push(bar);
            }
        }
    }
    let bpb = chart.beats_per_bar as f64;
    let mut t = 0.0;
    for bar in bars {
        let n = bar.len() as f64;
        for (chord, scales, beats, voicings) in bar {
            let beats = beats.unwrap_or(bpb / n);
            chart.entries.push(Entry { chord, scales, voicings, start: t, beats });
            t += beats;
        }
    }
    if chart.entries.is_empty() {
        return Err(tr!("谱里没有和弦", "the chart has no chords").into());
    }
    Ok(chart)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAFT: &str = "key: C   tempo: 140   swing: 0.6\nDm7 : dorian : 4 | G7 : altered : 4 | Cmaj7 : lydian : 8\n";

    #[test]
    fn the_original_draft_format() {
        let book = ScaleBook::default();
        let c = parse_chart(DRAFT, &book).unwrap();
        assert_eq!((c.key, c.tempo, c.swing), (0, 140.0, 0.6));
        let v: Vec<_> = c.entries.iter().map(|e| (e.chord.symbol.as_str(), e.scales.first().map(String::as_str), e.start, e.beats)).collect();
        assert_eq!(
            v,
            vec![
                ("Dm7", Some("dorian"), 0.0, 4.0),
                ("G7", Some("altered"), 4.0, 4.0),
                ("Cmaj7", Some("lydian"), 8.0, 8.0)
            ]
        );
        assert_eq!(c.total_beats(), 16.0);
        assert_eq!(c.index_at(5.5), Some(1));
        assert_eq!(c.index_at(17.0), Some(0)); // 循环
    }

    #[test]
    fn bars_split_and_repeat() {
        let book = ScaleBook::default();
        let text = "title: ii-V\nkey: Bb\ntime: 4\n# 两个和弦平分一小节\nCm7 F7 | Bbmaj7 | % |\n";
        let c = parse_chart(text, &book).unwrap();
        assert_eq!(c.title, "ii-V");
        assert_eq!(c.key, 10);
        let v: Vec<_> = c.entries.iter().map(|e| (e.chord.symbol.as_str(), e.start, e.beats)).collect();
        assert_eq!(v, vec![("Cm7", 0.0, 2.0), ("F7", 2.0, 2.0), ("Bbmaj7", 4.0, 4.0), ("Bbmaj7", 8.0, 4.0)]);
        // 没写音阶的用推荐第一个
        assert_eq!(c.scale_name(&book, 1, 0), Some("mixolydian"));
    }

    #[test]
    fn voicing_field_and_round_trip() {
        let book = ScaleBook::default();
        let src = "title: t\nkey: F tempo: 180 swing: 0.66\nGm7 : dorian : 4 : rootlessB | C7 C7alt | Fmaj7 : 8 : drop2 |";
        let c = parse_chart(src, &book).unwrap();
        assert_eq!(c.entries[0].voicings, vec![Kind::RootlessB]);
        assert_eq!(c.voicing_of(1, 0), Kind::RootlessA);
        assert_eq!(c.entries[3].voicings, vec![Kind::Drop2]);
        let back = parse_chart(&c.to_text(&book), &book).unwrap();
        assert_eq!(back, c);
        assert!(parse_chart("C : inv3", &book).is_err()); // 三和弦没有第三转位
    }

    #[test]
    fn custom_voicing_in_chart() {
        let mut book = ScaleBook::default();
        book.add_voicing("guide", "3 7 9 13").unwrap();
        let c = parse_chart("Dm7 : guide | G7 : altered : 4 : guide | Cmaj7 |", &book).unwrap();
        assert_eq!(c.entries[0].voicings, vec![Kind::Custom(0)]);
        assert_eq!(c.entries[1].scales, vec!["altered".to_string()]);
        assert!(c.to_text(&book).contains("G7 : altered : 4 : guide"));
        assert_eq!(parse_chart(&c.to_text(&book), &book).unwrap(), c);
    }

    #[test]
    fn multiple_scales_and_voicings_rotate() {
        let mut book = ScaleBook::default();
        book.add_voicing("guide", "3 7 9 13").unwrap();
        let src = "G7 : altered, half-whole, mixolydian : 4 : rootlessB, guide | Cmaj7 : 4 |";
        let c = parse_chart(src, &book).unwrap();
        assert_eq!(c.entries[0].scales, vec!["altered", "half-whole", "mixolydian"]);
        assert_eq!(c.scale_name(&book, 0, 0), Some("altered"));
        assert_eq!(c.scale_name(&book, 0, 1), Some("half-whole"));
        assert_eq!(c.scale_name(&book, 0, 3), Some("altered"));
        assert_eq!(c.voicing_of(0, 0), Kind::RootlessB);
        assert_eq!(c.voicing_of(0, 1), Kind::Custom(0));
        assert_eq!(c.voicing_of(0, 2), Kind::RootlessB);
        assert_eq!(c.scale_name(&book, 1, 5), Some("ionian"));
        assert_eq!(parse_chart(&c.to_text(&book), &book).unwrap(), c);
    }

    #[test]
    fn bom_is_ignored() {
        let book = ScaleBook::default();
        let c = parse_chart("\u{feff}title: x\nkey: F\nGm7 C7 |", &book).unwrap();
        assert_eq!((c.title.as_str(), c.key), ("x", 5));
    }

    #[test]
    fn sharps_are_not_comments() {
        let book = ScaleBook::default();
        let c = parse_chart("# 注释\nF#m7 B7 | Fmaj7#11 | % # 行尾注释\n", &book).unwrap();
        let v: Vec<_> = c.entries.iter().map(|e| e.chord.symbol.as_str()).collect();
        assert_eq!(v, vec!["F#m7", "B7", "Fmaj7#11", "Fmaj7#11"]);
    }

    #[test]
    fn errors_point_at_the_line() {
        let book = ScaleBook::default();
        let e = parse_chart("key: C\nDm7 | G7 : nonsense |", &book).unwrap_err();
        assert!(e.starts_with("第 2 行") && e.contains("altered"), "{e}");
        assert!(parse_chart("tempo: 999\nC", &book).is_err());
        assert!(parse_chart("% | C", &book).is_err());
        assert!(parse_chart("key: C", &book).is_err());
    }
}

/// 命令行查看：每个和弦用的音阶、可选音阶、十二个音的角色。
pub fn print_chart(path: &str) -> Result<(), Box<dyn std::error::Error>> {
    use crate::theory::{note_name, role, Role};
    let book = ScaleBook::with_user_files()?;
    let text = std::fs::read_to_string(path)?;
    let chart = parse_chart(&text, &book)?;
    tprintln!(
        "{}  调 {}  {} BPM  swing {}  {}/4  共 {} 拍",
        "{}  key {}  {} BPM  swing {}  {}/4  {} beats",
        if chart.title.is_empty() { path } else { &chart.title },
        note_name(chart.key, true),
        chart.tempo,
        chart.swing,
        chart.beats_per_bar,
        chart.total_beats()
    );
    tprintln!("图例：● 和弦音  ○ 张力音  ✕ 避免音  · 音阶外\n", "Legend: ● chord tone  ○ tension  ✕ avoid note  · outside\n");
    for (i, e) in chart.entries.iter().enumerate() {
        let name = chart.scale_name(&book, i, 0).unwrap_or("?");
        let scale = book.get(name).ok_or(tr!("音阶丢了", "scale missing"))?;
        let mut marks = String::new();
        for k in 0..12u8 {
            let pc = (e.chord.root + k) % 12;
            let m = match role(&e.chord, scale, pc) {
                Role::ChordTone => "●",
                Role::Tension => "○",
                Role::Avoid => "✕",
                Role::Outside => "·",
            };
            marks += &format!("{}{m} ", note_name(pc, true));
        }
        let others: Vec<_> = book.candidates(&e.chord).iter().map(|s| s.name.clone()).filter(|n| n != name).collect();
        tprintln!("第 {:>4} 拍  {:<10} 音阶 {:<16} {}", "beat {:>4}  {:<10} scale {:<16} {}", e.start, e.chord.symbol, name, marks);
        tprintln!("{:>19}可选音阶：{}", "{:>19}other scales: {}", "", others.join("、"));
        let vs: Vec<String> = crate::voicing::options_in(&e.chord, &book)
            .into_iter()
            .map(|k| {
                let notes: Vec<String> = crate::voicing::realize(&book, &e.chord, scale, k, 50)
                    .iter()
                    .map(|&n| format!("{}{}", note_name(n % 12, true), n / 12 - 1))
                    .collect();
                format!("{} [{}]", k.label_in(&book), notes.join(" "))
            })
            .collect();
        tprintln!("{:>19}voicing：{}", "{:>19}voicings: {}", "", vs.join("  "));
    }
    for (feel, label) in [(crate::bass::Feel::Walking, "Walking bass"), (crate::bass::Feel::TwoFeel, "2-feel bass")] {
        tprintln!("\n{label}（seed 1）：", "\n{label} (seed 1):");
        let line = crate::bass::generate(&chart, &book, feel, 1, 0);
        let bpb = chart.beats_per_bar as f64;
        let mut bar = String::new();
        let mut bar_no = 0;
        for n in &line {
            let b = (n.beat / bpb).floor() as usize;
            if b != bar_no && !bar.is_empty() {
                println!("  {:>3} | {bar}", bar_no + 1);
                bar.clear();
            }
            bar_no = b;
            bar += &format!("{:<5}", format!("{}{}", note_name(n.note % 12, true), n.note / 12 - 1));
        }
        println!("  {:>3} | {bar}", bar_no + 1);
    }
    Ok(())
}
