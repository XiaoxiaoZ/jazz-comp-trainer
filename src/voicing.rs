//! 和弦 voicing：给出可选的排法，由用户挑。9 度、13 度用哪个（b9/9/#9、b13/13）按所选音阶决定。

use crate::theory::{Chord, Family, Scale, ScaleBook};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 原位（1 3 5 7）
    Root,
    /// 第 n 转位（n = 1..3）
    Inversion(u8),
    /// Rootless A 型：3 5 7 9（属七：3 13 7 9）
    RootlessA,
    /// Rootless B 型：7 9 3 5（属七：7 9 3 13）
    RootlessB,
    /// Shell：1 3 7
    ShellA,
    /// Shell：1 7 3
    ShellB,
    /// Drop 2：原位密集排列把从上数第 2 个音降八度
    Drop2,
    /// 自定义 voicing，编号指向 ScaleBook::voicings。
    Custom(u8),
}

/// 自定义 voicing：从低到高的级数，比如 ["3","7","9","13"]。
#[derive(Clone, Debug, PartialEq)]
pub struct CustomVoicing {
    pub name: String,
    pub degrees: Vec<String>,
}

/// 级数记号 → 相对根音的半音数。1 3 5 7 9 11 13 按和弦和音阶取实际的音；带升降号的按字面。
pub fn resolve_degree(chord: &Chord, scale: &Scale, tok: &str) -> Option<u8> {
    let in_scale = |x: u8| scale.steps.contains(&x);
    Some(match tok {
        "1" | "R" | "r" => 0,
        "3" => third(chord),
        "5" => fifth(chord),
        "7" => {
            if has_seventh(chord) {
                seventh(chord)
            } else if chord.tones.contains(&9) {
                9
            } else if in_scale(11) && !in_scale(10) {
                11
            } else {
                10
            }
        }
        "9" => ninth(chord, scale).unwrap_or(2),
        "11" => {
            if in_scale(5) || !in_scale(6) {
                5
            } else {
                6
            }
        }
        "13" => thirteenth(chord, scale).unwrap_or(9),
        "2" => 2,
        "b9" | "b2" => 1,
        "#9" => 3,
        "b3" => 3,
        "4" => 5,
        "#11" | "#4" | "b5" => 6,
        "#5" | "b13" | "b6" => 8,
        "6" => 9,
        "b7" => 10,
        "maj7" | "M7" => 11,
        _ => return None,
    })
}

/// 检查并切分级数串。
pub fn parse_degrees(text: &str) -> Result<Vec<String>, String> {
    let toks: Vec<String> = text
        .split(|c: char| c.is_whitespace() || c == ',' || c == '-')
        .filter(|t| !t.is_empty())
        .map(String::from)
        .collect();
    if toks.len() < 2 {
        return Err(tr!("至少写两个级数", "write at least two degrees").into());
    }
    if toks.len() > 8 {
        return Err(tr!("最多 8 个音", "at most 8 notes").into());
    }
    let probe = crate::theory::parse_chord("C7").unwrap();
    let sc = Scale { name: String::new(), steps: vec![0, 2, 4, 5, 7, 9, 10], custom: false };
    for t in &toks {
        if resolve_degree(&probe, &sc, t).is_none() {
            return Err(trf!("不认识级数 {t:?}；可用 1 3 5 7 9 11 13，或 b9 #9 #11 b13 b3 b5 #5 6 b7 2 4", "unknown degree {t:?}; use 1 3 5 7 9 11 13, or b9 #9 #11 b13 b3 b5 #5 6 b7 2 4"));
        }
    }
    Ok(toks)
}

impl Kind {
    /// 写进和弦谱里的关键字。
    pub fn key(self) -> String {
        match self {
            Kind::Root => "root".into(),
            Kind::Inversion(n) => format!("inv{n}"),
            Kind::RootlessA => "rootlessA".into(),
            Kind::RootlessB => "rootlessB".into(),
            Kind::ShellA => "shell137".into(),
            Kind::ShellB => "shell173".into(),
            Kind::Drop2 => "drop2".into(),
            Kind::Custom(i) => format!("custom{i}"),
        }
    }

    /// 写进谱里的名字（自定义 voicing 用它的名字）。
    pub fn key_in(self, book: &ScaleBook) -> String {
        match self {
            Kind::Custom(i) => book.voicings.get(i as usize).map(|v| v.name.clone()).unwrap_or_default(),
            k => k.key(),
        }
    }

    pub fn label_in(self, book: &ScaleBook) -> String {
        match self {
            Kind::Custom(i) => book
                .voicings
                .get(i as usize)
                .map(|v| trf!("{}（{}）", "{} ({})", v.name, v.degrees.join(" ")))
                .unwrap_or_default(),
            k => k.label(),
        }
    }

    pub fn from_key(k: &str) -> Option<Kind> {
        Some(match k.to_ascii_lowercase().as_str() {
            "root" => Kind::Root,
            "inv1" => Kind::Inversion(1),
            "inv2" => Kind::Inversion(2),
            "inv3" => Kind::Inversion(3),
            "rootlessa" => Kind::RootlessA,
            "rootlessb" => Kind::RootlessB,
            "shell137" => Kind::ShellA,
            "shell173" => Kind::ShellB,
            "drop2" => Kind::Drop2,
            _ => return None,
        })
    }

    pub fn label(self) -> String {
        match self {
            Kind::Root => tr!("原位", "Root position").into(),
            Kind::Inversion(n) => trf!("第{}转位", "{} inversion", if crate::i18n::is_en() { ["", "1st", "2nd", "3rd"] } else { ["", "一", "二", "三"] }[n as usize]),
            Kind::RootlessA => "Rootless A".into(),
            Kind::RootlessB => "Rootless B".into(),
            Kind::ShellA => "Shell 1-3-7".into(),
            Kind::ShellB => "Shell 1-7-3".into(),
            Kind::Drop2 => "Drop 2".into(),
            Kind::Custom(i) => trf!("自定义 {i}", "Custom {i}"),
        }
    }
}

/// 这个和弦能选哪些 voicing。第一个是默认（七和弦默认 Rootless A）。
/// 内置 voicing 加上所有自定义 voicing。
pub fn options_in(chord: &Chord, book: &ScaleBook) -> Vec<Kind> {
    let mut v = options(chord);
    v.extend((0..book.voicings.len()).map(|i| Kind::Custom(i as u8)));
    v
}

/// 算出具体的音（MIDI 音高），自定义 voicing 从 book 里查。
pub fn realize(book: &ScaleBook, chord: &Chord, scale: &Scale, kind: Kind, low: u8) -> Vec<u8> {
    if let Kind::Custom(i) = kind {
        if let Some(cv) = book.voicings.get(i as usize) {
            let rel: Vec<u8> = cv.degrees.iter().filter_map(|d| resolve_degree(chord, scale, d)).collect();
            return stack(chord.root, &rel, low);
        }
        return voice(chord, scale, Kind::Root, low);
    }
    voice(chord, scale, kind, low)
}

pub fn options(chord: &Chord) -> Vec<Kind> {
    let four = chord.tones.len() >= 4;
    let mut v = Vec::new();
    if four {
        v.extend([Kind::RootlessA, Kind::RootlessB]);
        if has_seventh(chord) {
            v.extend([Kind::ShellA, Kind::ShellB]);
        }
        v.push(Kind::Drop2);
    }
    v.push(Kind::Root);
    let inv = if four { 3 } else { 2 };
    v.extend((1..=inv).map(Kind::Inversion));
    v
}

fn has_seventh(chord: &Chord) -> bool {
    chord.tones.iter().any(|&t| t == 10 || t == 11)
        || (chord.family == Family::Dim && chord.tones.contains(&9))
}

/// 和弦的"三度"：sus 和弦用 4 度代替。
fn third(chord: &Chord) -> u8 {
    *chord.tones.iter().find(|&&t| (3..=5).contains(&t)).unwrap_or(&4)
}

fn fifth(chord: &Chord) -> u8 {
    *chord.tones.iter().find(|&&t| (6..=8).contains(&t)).unwrap_or(&7)
}

/// 七度（6 和弦、减七用 6 度位置）。
fn seventh(chord: &Chord) -> u8 {
    *chord.tones.iter().find(|&&t| (9..=11).contains(&t)).unwrap_or(&10)
}

/// 9 度：和弦写明的优先，其次音阶里有的（2 > b2 > #2）。都没有返回 None。
fn ninth(chord: &Chord, scale: &Scale) -> Option<u8> {
    for e in [13u8, 14, 15] {
        if chord.extensions.contains(&e) {
            return Some(e - 12);
        }
    }
    [2u8, 1, 3].into_iter().find(|i| scale.steps.contains(i) && !chord.tones.contains(i))
}

/// 13 度：和弦写明的优先，其次音阶里的 6 > b6。
fn thirteenth(chord: &Chord, scale: &Scale) -> Option<u8> {
    for e in [21u8, 20] {
        if chord.extensions.contains(&e) {
            return Some(e - 12);
        }
    }
    [9u8, 8].into_iter().find(|i| scale.steps.contains(i))
}

/// 把一串音级（相对根音，按从低到高的顺序）排成实际音高：每个音比前一个高，最低音落在 [low, low+12)。
fn stack(root: u8, rel: &[u8], low: u8) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    for &r in rel {
        let pc = (root + r) % 12;
        let mut n = match out.last() {
            None => low + (pc + 12 - low % 12) % 12,
            Some(&prev) => prev + 1 + (pc + 12 - (prev + 1) % 12) % 12,
        };
        if out.is_empty() && n >= low + 12 {
            n -= 12;
        }
        out.push(n);
    }
    out
}

/// 按所选 voicing 排出音高（MIDI 音号，升序）。`low` 是最低音的下限，常用 50（D3）左右。
pub fn voice(chord: &Chord, scale: &Scale, kind: Kind, low: u8) -> Vec<u8> {
    let (r, t3, t5, t7) = (0u8, third(chord), fifth(chord), seventh(chord));
    let nine = ninth(chord, scale).unwrap_or(r);
    let dominant = matches!(chord.family, Family::Dominant);
    // 属七的 rootless 用 13 代替 5（没有 13 可用就退回 5）
    let five_or_13 = if dominant { thirteenth(chord, scale).unwrap_or(t5) } else { t5 };
    let close: Vec<u8> = chord.tones.clone();
    let rel: Vec<u8> = match kind {
        Kind::Root | Kind::Custom(_) => close.clone(),
        Kind::Inversion(n) => {
            let n = (n as usize).min(close.len() - 1);
            close[n..].iter().chain(&close[..n]).copied().collect()
        }
        Kind::RootlessA => vec![t3, five_or_13, t7, nine],
        Kind::RootlessB => vec![t7, nine, t3, five_or_13],
        Kind::ShellA => vec![r, t3, t7],
        Kind::ShellB => vec![r, t7, t3],
        Kind::Drop2 => {
            // 原位密集 1 3 5 7 → 从上数第 2 个（5）降八度：5 1 3 7
            let mut v = close.clone();
            let k = v.len() - 2;
            let d = v.remove(k);
            v.insert(0, d);
            v
        }
    };
    let mut notes = stack(chord.root, &rel, low);
    if kind == Kind::Drop2 {
        // stack 会把降下去的音排成最低音，其余在它上面——正是 drop 2 的形状
        notes.sort_unstable();
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theory::{note_name, parse_chord, ScaleBook};

    fn names(sym: &str, scale: &str, kind: Kind) -> String {
        let book = ScaleBook::default();
        let c = parse_chord(sym).unwrap();
        let v = voice(&c, book.get(scale).unwrap(), kind, 50);
        v.iter().map(|&n| format!("{}{}", note_name(n % 12, true), n / 12 - 1)).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn custom_voicings() {
        let mut book = ScaleBook::default();
        book.add_voicing("sowhat", "1 4 b7 b3 5").unwrap();
        book.add_voicing("guide", "3 7 9 13").unwrap();
        let show = |sym: &str, scale: &str, name: &str| {
            let c = parse_chord(sym).unwrap();
            let i = book.voicings.iter().position(|v| v.name == name).unwrap();
            realize(&book, &c, book.get(scale).unwrap(), Kind::Custom(i as u8), 50)
                .iter()
                .map(|&n| format!("{}{}", note_name(n % 12, true), n / 12 - 1))
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(show("Dm7", "dorian", "sowhat"), "D3 G3 C4 F4 A4");
        assert_eq!(show("G7", "altered", "guide"), "B3 F4 Ab4 Eb5");
        assert_eq!(show("G7", "mixolydian", "guide"), "B3 F4 A4 E5");
        assert_eq!(show("Cmaj7", "lydian", "guide"), "E3 B3 D4 A4");
        assert!(book.add_voicing("bad", "3 x").is_err());
        assert!(book.add_voicing("dorian", "3 7").is_err());
    }

    #[test]
    fn classic_ii_v_i_rootless() {
        // Dm9 A 型 / G13 B 型 / Cmaj9 A 型 —— 教科书上的 ii-V-I
        assert_eq!(names("Dm7", "dorian", Kind::RootlessA), "F3 A3 C4 E4");
        assert_eq!(names("G7", "mixolydian", Kind::RootlessB), "F3 A3 B3 E4");
        assert_eq!(names("Cmaj7", "ionian", Kind::RootlessA), "E3 G3 B3 D4");
    }

    #[test]
    fn extensions_follow_the_scale() {
        // G7 配 altered：9 → b9，13 → b13
        assert_eq!(names("G7", "altered", Kind::RootlessA), "B3 Eb4 F4 Ab4");
        // 写明 #9 就用 #9
        assert_eq!(names("G7#9", "half-whole", Kind::RootlessB), "F3 Bb3 B3 E4");
    }

    #[test]
    fn inversions_shells_drop2() {
        assert_eq!(names("Cmaj7", "ionian", Kind::Root), "C4 E4 G4 B4");
        assert_eq!(names("Cmaj7", "ionian", Kind::Inversion(1)), "E3 G3 B3 C4");
        assert_eq!(names("Cmaj7", "ionian", Kind::Inversion(3)), "B3 C4 E4 G4");
        assert_eq!(names("C", "ionian", Kind::Inversion(2)), "G3 C4 E4");
        assert_eq!(names("Dm7", "dorian", Kind::ShellA), "D3 F3 C4");
        assert_eq!(names("Dm7", "dorian", Kind::ShellB), "D3 C4 F4");
        assert_eq!(names("Cmaj7", "ionian", Kind::Drop2), "G3 C4 E4 B4");
    }

    #[test]
    fn options_depend_on_the_chord() {
        let c = parse_chord("C").unwrap();
        assert_eq!(options(&c), vec![Kind::Root, Kind::Inversion(1), Kind::Inversion(2)]);
        let c = parse_chord("Dm7").unwrap();
        assert_eq!(options(&c)[0], Kind::RootlessA);
        assert!(options(&c).contains(&Kind::Inversion(3)));
        // 每种选项排出来的音都按升序，最低音在 [50, 62)
        let book = ScaleBook::default();
        for sym in ["Dm7", "G7alt", "Cmaj7#11", "Bm7b5", "Ebdim7", "F7sus4", "Am6"] {
            let c = parse_chord(sym).unwrap();
            let s = book.candidates(&c)[0];
            for k in options(&c) {
                let v = voice(&c, s, k, 50);
                assert!(v.windows(2).all(|w| w[0] < w[1]), "{sym} {k:?} {v:?}");
                assert!((50..62).contains(&v[0]), "{sym} {k:?} {v:?}");
            }
        }
    }
}
