//! 乐理核心：音名、和弦符号、音阶库（内置 + 自定义）、每个音在当前和弦/音阶下的角色。
//! 只做计算，不管声音和显示。

/// 音级 0..12（C=0）。
pub type Pc = u8;

const SHARP_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const FLAT_NAMES: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

pub fn note_name(pc: Pc, flats: bool) -> &'static str {
    if flats { FLAT_NAMES[pc as usize % 12] } else { SHARP_NAMES[pc as usize % 12] }
}

/// 解析开头的音名（C、Eb、F#、Bbb 不支持），返回 (音级, 用掉的字节数)。
pub fn parse_note(s: &str) -> Option<(Pc, usize)> {
    let mut it = s.char_indices();
    let (_, c) = it.next()?;
    let base: i32 = match c.to_ascii_uppercase() {
        'C' => 0, 'D' => 2, 'E' => 4, 'F' => 5, 'G' => 7, 'A' => 9, 'B' => 11,
        _ => return None,
    };
    let mut len = c.len_utf8();
    let mut v = base;
    if let Some((_, a)) = it.next() {
        match a {
            'b' | '♭' => { v -= 1; len += a.len_utf8(); }
            '#' | '♯' => { v += 1; len += a.len_utf8(); }
            _ => {}
        }
    }
    Some((v.rem_euclid(12) as Pc, len))
}

/// 和弦大类：决定给哪些音阶候选、默认 voicing 怎么排。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Major,
    Minor,
    MinorMajor,
    Dominant,
    HalfDim,
    Dim,
    Sus,
    Aug,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chord {
    pub symbol: String,
    pub root: Pc,
    pub family: Family,
    /// 和弦音（相对根音的半音数，含 7 度；三和弦/六和弦按实际）。
    pub tones: Vec<u8>,
    /// 和弦符号里写明的延伸/变化音（相对根音，9 度写 14 等）。
    pub extensions: Vec<u8>,
    /// 写了 alt。
    pub altered: bool,
    /// 斜线低音。
    pub bass: Option<Pc>,
}

impl Chord {
    /// 和弦音的音级集合。
    pub fn tone_pcs(&self) -> Vec<Pc> {
        self.tones.iter().map(|&i| (self.root + i) % 12).collect()
    }
    pub fn extension_pcs(&self) -> Vec<Pc> {
        self.extensions.iter().map(|&i| (self.root + i) % 12).collect()
    }
}

/// 和弦性质写法 → (大类, 和弦音, 自带延伸)。按长度从长到短匹配。
const QUALITIES: &[(&str, Family, &[u8], &[u8])] = &[
    ("m(maj7)", Family::MinorMajor, &[0, 3, 7, 11], &[]),
    ("mMaj7", Family::MinorMajor, &[0, 3, 7, 11], &[]),
    ("-Δ7", Family::MinorMajor, &[0, 3, 7, 11], &[]),
    ("mM7", Family::MinorMajor, &[0, 3, 7, 11], &[]),
    ("maj13", Family::Major, &[0, 4, 7, 11], &[14, 21]),
    ("maj9", Family::Major, &[0, 4, 7, 11], &[14]),
    ("maj7", Family::Major, &[0, 4, 7, 11], &[]),
    ("m7b5", Family::HalfDim, &[0, 3, 6, 10], &[]),
    ("-7b5", Family::HalfDim, &[0, 3, 6, 10], &[]),
    ("7sus4", Family::Sus, &[0, 5, 7, 10], &[]),
    ("9sus4", Family::Sus, &[0, 5, 7, 10], &[14]),
    ("13sus", Family::Sus, &[0, 5, 7, 10], &[14, 21]),
    ("7sus", Family::Sus, &[0, 5, 7, 10], &[]),
    ("9sus", Family::Sus, &[0, 5, 7, 10], &[14]),
    ("dim7", Family::Dim, &[0, 3, 6, 9], &[]),
    ("min7", Family::Minor, &[0, 3, 7, 10], &[]),
    ("aug7", Family::Dominant, &[0, 4, 8, 10], &[]),
    ("sus4", Family::Sus, &[0, 5, 7], &[]),
    ("ma7", Family::Major, &[0, 4, 7, 11], &[]),
    ("Δ7", Family::Major, &[0, 4, 7, 11], &[]),
    ("M7", Family::Major, &[0, 4, 7, 11], &[]),
    ("m11", Family::Minor, &[0, 3, 7, 10], &[14, 17]),
    ("-11", Family::Minor, &[0, 3, 7, 10], &[14, 17]),
    ("m9", Family::Minor, &[0, 3, 7, 10], &[14]),
    ("-9", Family::Minor, &[0, 3, 7, 10], &[14]),
    ("m7", Family::Minor, &[0, 3, 7, 10], &[]),
    ("-7", Family::Minor, &[0, 3, 7, 10], &[]),
    ("m6", Family::Minor, &[0, 3, 7, 9], &[]),
    ("-6", Family::Minor, &[0, 3, 7, 9], &[]),
    ("ø7", Family::HalfDim, &[0, 3, 6, 10], &[]),
    ("°7", Family::Dim, &[0, 3, 6, 9], &[]),
    ("o7", Family::Dim, &[0, 3, 6, 9], &[]),
    ("+7", Family::Dominant, &[0, 4, 8, 10], &[]),
    ("69", Family::Major, &[0, 4, 7, 9], &[14]),
    ("13", Family::Dominant, &[0, 4, 7, 10], &[14, 21]),
    ("11", Family::Dominant, &[0, 4, 7, 10], &[14, 17]),
    ("dim", Family::Dim, &[0, 3, 6], &[]),
    ("min", Family::Minor, &[0, 3, 7], &[]),
    ("aug", Family::Aug, &[0, 4, 8], &[]),
    ("sus", Family::Sus, &[0, 5, 7], &[]),
    ("Δ", Family::Major, &[0, 4, 7, 11], &[]),
    ("ø", Family::HalfDim, &[0, 3, 6, 10], &[]),
    ("°", Family::Dim, &[0, 3, 6], &[]),
    ("o", Family::Dim, &[0, 3, 6], &[]),
    ("+", Family::Aug, &[0, 4, 8], &[]),
    ("6", Family::Major, &[0, 4, 7, 9], &[]),
    ("7", Family::Dominant, &[0, 4, 7, 10], &[]),
    ("9", Family::Dominant, &[0, 4, 7, 10], &[14]),
    ("m", Family::Minor, &[0, 3, 7], &[]),
    ("-", Family::Minor, &[0, 3, 7], &[]),
    ("", Family::Major, &[0, 4, 7], &[]),
];

/// 后缀里的变化音。
const ALTERATIONS: &[(&str, u8)] = &[
    ("b13", 20), ("#11", 18), ("b9", 13), ("#9", 15), ("13", 21), ("11", 17), ("9", 14),
];

/// 解析和弦符号，如 Dm7、G7alt、Bbmaj7#11、F#m7b5、C7b9/E。
pub fn parse_chord(sym: &str) -> Result<Chord, String> {
    let s = sym.trim();
    let (root, n) = parse_note(s).ok_or_else(|| trf!("和弦 {s:?}：开头不是音名", "chord {s:?}: does not start with a note name"))?;
    let (body, bass) = match s[n..].rsplit_once('/') {
        Some((b, x)) if parse_note(x).map(|(_, k)| k == x.len()).unwrap_or(false) => {
            (b, Some(parse_note(x).unwrap().0))
        }
        _ => (&s[n..], None),
    };
    let (q, family, tones, ext) = QUALITIES
        .iter()
        .filter(|(q, ..)| body.starts_with(q))
        .max_by_key(|(q, ..)| q.len())
        .copied()
        .ok_or_else(|| trf!("和弦 {s:?}：认不出性质", "chord {s:?}: unknown chord quality"))?;
    let mut tones = tones.to_vec();
    let mut extensions = ext.to_vec();
    let mut altered = false;
    let mut rest = body[q.len()..].trim_matches(|c| c == '(' || c == ')' || c == ',');
    while !rest.is_empty() {
        rest = rest.trim_start_matches(|c| c == '(' || c == ')' || c == ',' || c == ' ');
        if rest.is_empty() {
            break;
        }
        if let Some(r) = rest.strip_prefix("alt") {
            altered = true;
            extensions.extend([13, 15, 18, 20]);
            tones.retain(|&t| t != 7); // alt 和弦不弹 5 度
            rest = r;
        } else if let Some(r) = rest.strip_prefix("b5") {
            for t in &mut tones { if *t == 7 { *t = 6; } }
            rest = r;
        } else if let Some(r) = rest.strip_prefix("#5") {
            for t in &mut tones { if *t == 7 { *t = 8; } }
            rest = r;
        } else if let Some(r) = rest.strip_prefix("add") {
            rest = r;
        } else if let Some((a, v)) = ALTERATIONS.iter().find(|(a, _)| rest.starts_with(a)) {
            // 写了 b9/#9 就不再自带的 9
            if matches!(*v, 13 | 15) { extensions.retain(|&e| e != 14); }
            if *v == 20 { extensions.retain(|&e| e != 21); }
            extensions.push(*v);
            rest = &rest[a.len()..];
        } else {
            return Err(trf!("和弦 {s:?}：看不懂 {rest:?}", "chord {s:?}: cannot read {rest:?}"));
        }
    }
    extensions.sort_unstable();
    extensions.dedup();
    Ok(Chord { symbol: s.to_string(), root, family, tones, extensions, altered, bass })
}

// ---------------------------------------------------------------------------
// 音阶

#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    pub name: String,
    /// 相对根音的半音数，升序，含 0。
    pub steps: Vec<u8>,
    pub custom: bool,
}

impl Scale {
    pub fn pcs(&self, root: Pc) -> Vec<Pc> {
        self.steps.iter().map(|&s| (root + s) % 12).collect()
    }
}

const BUILTIN: &[(&str, &[u8])] = &[
    ("ionian", &[0, 2, 4, 5, 7, 9, 11]),
    ("dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    ("lydian", &[0, 2, 4, 6, 7, 9, 11]),
    ("mixolydian", &[0, 2, 4, 5, 7, 9, 10]),
    ("aeolian", &[0, 2, 3, 5, 7, 8, 10]),
    ("locrian", &[0, 1, 3, 5, 6, 8, 10]),
    ("melodic minor", &[0, 2, 3, 5, 7, 9, 11]),
    ("harmonic minor", &[0, 2, 3, 5, 7, 8, 11]),
    ("lydian dominant", &[0, 2, 4, 6, 7, 9, 10]),
    ("altered", &[0, 1, 3, 4, 6, 8, 10]),
    ("locrian #2", &[0, 2, 3, 5, 6, 8, 10]),
    ("mixolydian b6", &[0, 2, 4, 5, 7, 8, 10]),
    ("phrygian dominant", &[0, 1, 4, 5, 7, 8, 10]),
    ("lydian augmented", &[0, 2, 4, 6, 8, 9, 11]),
    ("half-whole", &[0, 1, 3, 4, 6, 7, 9, 10]),
    ("whole-half", &[0, 2, 3, 5, 6, 8, 9, 11]),
    ("whole tone", &[0, 2, 4, 6, 8, 10]),
    ("bebop dominant", &[0, 2, 4, 5, 7, 9, 10, 11]),
    ("bebop major", &[0, 2, 4, 5, 7, 8, 9, 11]),
    ("blues", &[0, 3, 5, 6, 7, 10]),
    ("major pentatonic", &[0, 2, 4, 7, 9]),
    ("minor pentatonic", &[0, 3, 5, 7, 10]),
];

/// 音阶库：内置 + 用户自定义。
#[derive(Clone, Debug)]
pub struct ScaleBook {
    pub scales: Vec<Scale>,
    /// 自定义 voicing（不分和弦，按级数写）。
    pub voicings: Vec<crate::voicing::CustomVoicing>,
}

impl Default for ScaleBook {
    fn default() -> Self {
        ScaleBook {
            scales: BUILTIN
                .iter()
                .map(|(n, s)| Scale { name: n.to_string(), steps: s.to_vec(), custom: false })
                .collect(),
            voicings: Vec::new(),
        }
    }
}

impl ScaleBook {
    /// 内置音阶，再读当前文件夹里的 scales.txt 和 voicings.txt（命令行用；文件不存在就跳过，写错了报错）。
    pub fn with_user_files() -> Result<Self, String> {
        let mut book = Self::default();
        if let Ok(t) = std::fs::read_to_string("scales.txt") {
            book.load_custom(&t).map_err(|e| format!("scales.txt: {e}"))?;
        }
        if let Ok(t) = std::fs::read_to_string("voicings.txt") {
            book.load_voicings(&t).map_err(|e| format!("voicings.txt: {e}"))?;
        }
        Ok(book)
    }

    pub fn get(&self, name: &str) -> Option<&Scale> {
        let n = name.trim().to_lowercase();
        self.scales.iter().find(|s| s.name.to_lowercase() == n)
    }

    /// 加一个自定义音阶。音按 C 为根写，如 "C D Eb F# G A Bb"；也接受半音数 "0 2 3 6 7 9 10"。
    pub fn add_custom(&mut self, name: &str, notes: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(tr!("音阶名不能为空", "scale name cannot be empty").into());
        }
        if BUILTIN.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
            return Err(trf!("{name:?} 和内置音阶重名", "{name:?} clashes with a built-in scale"));
        }
        let mut steps = Vec::new();
        for tok in notes.split_whitespace() {
            let v = if let Ok(n) = tok.parse::<u8>() {
                if n > 11 { return Err(trf!("半音数 {n} 超出 0–11", "semitone {n} is outside 0–11")); }
                n
            } else {
                match parse_note(tok) {
                    Some((pc, k)) if k == tok.len() => pc,
                    _ => return Err(trf!("看不懂音 {tok:?}", "cannot read note {tok:?}")),
                }
            };
            steps.push(v);
        }
        steps.sort_unstable();
        steps.dedup();
        if steps.first() != Some(&0) {
            return Err(tr!("自定义音阶必须包含根音（C / 0）", "a custom scale must contain the root (C / 0)").into());
        }
        if steps.len() < 3 {
            return Err(tr!("至少要 3 个音", "at least 3 notes are needed").into());
        }
        self.scales.retain(|s| !s.name.eq_ignore_ascii_case(name));
        self.scales.push(Scale { name: name.to_string(), steps, custom: true });
        Ok(())
    }

    /// 读自定义音阶文件：每行 `名字: 音 音 音 …`，# 开头是注释。
    pub fn load_custom(&mut self, text: &str) -> Result<usize, String> {
        let mut n = 0;
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, notes) = line.split_once(':').ok_or(trf!("第 {} 行缺少冒号", "line {}: missing colon", i + 1))?;
            self.add_custom(name, notes).map_err(|e| trf!("第 {} 行：{e}", "line {}: {e}", i + 1))?;
            n += 1;
        }
        Ok(n)
    }

    /// 添加或更新一个自定义 voicing。degrees 例：`3 7 9 13`。
    pub fn add_voicing(&mut self, name: &str, degrees: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.contains(':') || name.contains('|') || name.contains(' ') {
            return Err(tr!("voicing 名字不能为空，也不能含空格、冒号或竖线", "a voicing name cannot be empty or contain spaces, colons or bars").into());
        }
        if name.parse::<f64>().is_ok() || crate::voicing::Kind::from_key(name).is_some() || self.get(name).is_some() {
            return Err(trf!("{name:?} 和拍数、内置 voicing 或音阶名冲突", "{name:?} clashes with a beat count, a built-in voicing or a scale name"));
        }
        let degrees = crate::voicing::parse_degrees(degrees)?;
        let v = crate::voicing::CustomVoicing { name: name.to_string(), degrees };
        match self.voicings.iter_mut().find(|x| x.name.eq_ignore_ascii_case(name)) {
            Some(x) => *x = v,
            None => self.voicings.push(v),
        }
        Ok(())
    }

    pub fn voicing_index(&self, name: &str) -> Option<u8> {
        self.voicings.iter().position(|v| v.name.eq_ignore_ascii_case(name)).map(|i| i as u8)
    }

    pub fn load_voicings(&mut self, text: &str) -> Result<usize, String> {
        let mut n = 0;
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, deg) = line.split_once(':').ok_or(trf!("第 {} 行缺少冒号", "line {}: missing colon", i + 1))?;
            self.add_voicing(name, deg).map_err(|e| trf!("第 {} 行：{e}", "line {}: {e}", i + 1))?;
            n += 1;
        }
        Ok(n)
    }

    pub fn voicings_text(&self) -> String {
        let mut out = String::from(tr!("# 自定义 voicing：名字: 从低到高的级数\n", "# Custom voicings: name: degrees from low to high\n"));
        for v in &self.voicings {
            out += &format!("{}: {}\n", v.name, v.degrees.join(" "));
        }
        out
    }

    /// 把自定义音阶写回文本（以 C 为根的音名）。
    pub fn custom_text(&self) -> String {
        let mut out = String::from(tr!("# 自定义音阶：名字: 以 C 为根的音\n", "# Custom scales: name: notes with C as the root\n"));
        for s in self.scales.iter().filter(|s| s.custom) {
            let notes: Vec<_> = s.steps.iter().map(|&x| note_name(x, true)).collect();
            out += &format!("{}: {}\n", s.name, notes.join(" "));
        }
        out
    }

    /// 给这个和弦推荐的音阶，按推荐程度排序；第一个是默认。自定义音阶里能容下全部和弦音的排在后面。
    pub fn candidates(&self, chord: &Chord) -> Vec<&Scale> {
        let has = |e: u8| chord.extensions.contains(&e);
        let names: Vec<&str> = match chord.family {
            Family::Major if has(18) => vec!["lydian", "ionian", "bebop major"],
            Family::Major => vec!["ionian", "lydian", "bebop major", "major pentatonic"],
            Family::Minor if chord.tones.contains(&9) => vec!["melodic minor", "dorian"],
            Family::Minor => vec!["dorian", "aeolian", "phrygian", "minor pentatonic", "blues"],
            Family::MinorMajor => vec!["melodic minor", "harmonic minor"],
            Family::HalfDim => vec!["locrian #2", "locrian"],
            Family::Dim => vec!["whole-half"],
            Family::Sus => vec!["mixolydian", "dorian"],
            Family::Aug => vec!["whole tone", "lydian augmented"],
            Family::Dominant => {
                let mut v = vec![
                    "mixolydian", "lydian dominant", "altered", "half-whole", "whole tone",
                    "phrygian dominant", "mixolydian b6", "bebop dominant", "blues",
                ];
                let front: &[&str] = if chord.altered || has(15) && has(13) {
                    &["altered", "half-whole"]
                } else if has(13) && has(21) || has(13) && has(15) {
                    &["half-whole", "altered"]
                } else if has(13) && has(20) {
                    &["phrygian dominant", "altered"]
                } else if has(13) {
                    &["half-whole", "phrygian dominant", "altered"]
                } else if has(15) {
                    &["altered", "half-whole"]
                } else if has(18) {
                    &["lydian dominant"]
                } else if chord.tones.contains(&8) {
                    &["whole tone", "altered"]
                } else if has(20) {
                    &["mixolydian b6", "altered"]
                } else {
                    &[]
                };
                v.retain(|n| !front.contains(n));
                front.iter().copied().chain(v).collect()
            }
        };
        let mut out: Vec<&Scale> = names.iter().filter_map(|n| self.get(n)).collect();
        // 只保留容得下和弦音和写明延伸音的；纯五度可以省（G7 配 altered / whole tone 很常见）
        let need: Vec<u8> = chord
            .tones
            .iter()
            .filter(|&&t| t != 7)
            .chain(&chord.extensions)
            .map(|i| i % 12)
            .collect();
        out.retain(|s| need.iter().all(|n| s.steps.contains(n)));
        for s in self.scales.iter().filter(|s| s.custom) {
            if need.iter().all(|n| s.steps.contains(n)) {
                out.push(s);
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// 音的角色

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// 和弦音（1 3 5 7）
    ChordTone,
    /// 张力音：音阶里、不是和弦音、也不是避免音
    Tension,
    /// 避免音：比某个和弦音高半音（属七上的 b9 除外）
    Avoid,
    /// 不在所选音阶里
    Outside,
}

/// 某个音级在 (和弦, 音阶) 下的角色。音阶以和弦根音为根。
/// 和弦音只算音阶里也有的那些（例如属七配 altered 时 5 度不算）。
pub fn role(chord: &Chord, scale: &Scale, pc: Pc) -> Role {
    let pc = pc % 12;
    let rel = (pc + 12 - chord.root) % 12;
    if !scale.steps.contains(&rel) {
        return Role::Outside;
    }
    let tones: Vec<u8> = chord.tones.iter().map(|t| t % 12).filter(|t| scale.steps.contains(t)).collect();
    if tones.contains(&rel) {
        return Role::ChordTone;
    }
    let written = chord.extensions.iter().any(|e| e % 12 == rel);
    let half_above = tones.contains(&((rel + 11) % 12));
    let dominant_b9 = rel == 1 && matches!(chord.family, Family::Dominant);
    if half_above && !written && !dominant_b9 {
        Role::Avoid
    } else {
        Role::Tension
    }
}

/// 某个音在这个和弦上的级数，按爵士习惯写：和弦音写 1 3 5 7，其余写 9 11 13 及其变化。
pub fn degree(chord: &Chord, pc: Pc) -> &'static str {
    let rel = (pc % 12 + 12 - chord.root) % 12;
    let tones: Vec<u8> = chord.tones.iter().map(|t| t % 12).collect();
    let has = |x: u8| tones.contains(&x);
    if has(rel) {
        return match rel {
            0 => "1",
            1 => "b2",
            2 => "2",
            3 => "b3",
            4 => "3",
            5 => "4",
            6 => "b5",
            7 => "5",
            8 => "#5",
            9 if has(6) && !has(10) && !has(11) => "bb7",
            9 => "6",
            10 => "b7",
            _ => "7",
        };
    }
    match rel {
        0 => "1",
        1 => "b9",
        2 => "9",
        3 if has(4) => "#9",
        3 => "b3",
        4 => "3",
        5 => "11",
        6 => "#11",
        7 => "5",
        8 => "b13",
        9 => "13",
        10 => "b7",
        _ => "7",
    }
}

/// 音阶从和弦根音起的每个音：(音级, 级数, 角色)。
pub fn scale_spelling(chord: &Chord, scale: &Scale) -> Vec<(Pc, &'static str, Role)> {
    scale
        .steps
        .iter()
        .map(|&st| {
            let pc = (chord.root + st) % 12;
            (pc, degree(chord, pc), role(chord, scale, pc))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn degrees(sym: &str, scale: &str) -> String {
        let book = ScaleBook::default();
        let c = parse_chord(sym).unwrap();
        let sc = book.get(scale).unwrap();
        scale_spelling(&c, sc).iter().map(|x| x.1).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn scale_degrees() {
        assert_eq!(degrees("Dm7", "dorian"), "1 9 b3 11 5 13 b7");
        assert_eq!(degrees("G7", "altered"), "1 b9 #9 3 #11 b13 b7");
        assert_eq!(degrees("Cmaj7", "lydian"), "1 9 3 #11 5 13 7");
        assert_eq!(degrees("Bm7b5", "locrian"), "1 b9 b3 11 b5 b13 b7");
    }

    fn roles(sym: &str, scale: &str) -> String {
        let book = ScaleBook::default();
        let c = parse_chord(sym).unwrap();
        let s = book.get(scale).unwrap();
        (0..12)
            .map(|pc| match role(&c, s, (c.root + pc) % 12) {
                Role::ChordTone => 'C',
                Role::Tension => 'T',
                Role::Avoid => 'A',
                Role::Outside => '.',
            })
            .collect()
    }

    #[test]
    fn notes() {
        assert_eq!(parse_note("Eb7"), Some((3, 2)));
        assert_eq!(parse_note("F#m"), Some((6, 2)));
        assert_eq!(parse_note("Cb"), Some((11, 2)));
        assert_eq!(parse_note("x"), None);
    }

    #[test]
    fn chord_symbols() {
        let c = parse_chord("Dm7").unwrap();
        assert_eq!((c.root, c.family, c.tones.clone()), (2, Family::Minor, vec![0, 3, 7, 10]));
        let c = parse_chord("Bbmaj7#11").unwrap();
        assert_eq!((c.root, c.family, c.extensions.clone()), (10, Family::Major, vec![18]));
        let c = parse_chord("G7alt").unwrap();
        assert!(c.altered && !c.tones.contains(&7));
        let c = parse_chord("F#m7b5").unwrap();
        assert_eq!((c.root, c.family), (6, Family::HalfDim));
        let c = parse_chord("C7b9/E").unwrap();
        assert_eq!((c.extensions.clone(), c.bass), (vec![13], Some(4)));
        let c = parse_chord("A7(#9,b13)").unwrap();
        assert_eq!(c.extensions, vec![15, 20]);
        let c = parse_chord("Ebm(maj7)").unwrap();
        assert_eq!(c.family, Family::MinorMajor);
        assert_eq!(parse_chord("C").unwrap().tones, vec![0, 4, 7]);
        assert_eq!(parse_chord("Ab13").unwrap().extensions, vec![14, 21]);
        assert!(parse_chord("H7").is_err());
        assert!(parse_chord("C7xyz").is_err());
    }

    #[test]
    fn roles_follow_the_half_step_rule() {
        // 半音:     1 b2 2 b3 3 4 #4 5 b6 6 b7 7
        assert_eq!(roles("Dm7", "dorian"), "C.TC.T.C.TC.");
        assert_eq!(roles("Cmaj7", "ionian"), "C.T.CA.C.T.C");
        assert_eq!(roles("Cmaj7", "lydian"), "C.T.C.TC.T.C");
        assert_eq!(roles("G7", "mixolydian"), "C.T.CA.C.TC.");
        // altered：b9 是属七张力；没有 5 度，所以 b13 不算避免音
        assert_eq!(roles("G7alt", "altered"), "CT.TC.T.T.C.");
        assert_eq!(roles("Am7", "aeolian"), "C.TC.T.CA.C.");
        assert_eq!(roles("Bm7b5", "locrian"), "CA.C.TC.T.C.");
    }

    #[test]
    fn candidates_depend_on_the_chord() {
        let book = ScaleBook::default();
        let first = |s: &str| book.candidates(&parse_chord(s).unwrap())[0].name.clone();
        assert_eq!(first("Dm7"), "dorian");
        assert_eq!(first("G7"), "mixolydian");
        assert_eq!(first("G7alt"), "altered");
        assert_eq!(first("G7#11"), "lydian dominant");
        assert_eq!(first("G7b9"), "half-whole");
        assert_eq!(first("Cmaj7#11"), "lydian");
        assert_eq!(first("Bm7b5"), "locrian #2");
        // 候选里每个都容得下和弦音
        let c = parse_chord("G7#9").unwrap();
        for s in book.candidates(&c) {
            assert!(s.steps.contains(&3) && s.steps.contains(&4), "{}", s.name);
        }
    }

    #[test]
    fn custom_scales() {
        let mut book = ScaleBook::default();
        book.add_custom("my dorian b2", "C Db Eb F G A Bb").unwrap();
        assert_eq!(book.get("My Dorian b2").unwrap().steps, vec![0, 1, 3, 5, 7, 9, 10]);
        assert!(book.add_custom("dorian", "C D").is_err());
        assert!(book.add_custom("no root", "D E F").is_err());
        // 能容下 Dm7 的自定义音阶会出现在候选末尾
        let c = parse_chord("Dm7").unwrap();
        assert_eq!(book.candidates(&c).last().unwrap().name, "my dorian b2");
        // 存了再读回来一样
        let text = book.custom_text();
        let mut b2 = ScaleBook::default();
        assert_eq!(b2.load_custom(&text).unwrap(), 1);
        assert_eq!(b2.get("my dorian b2").unwrap().steps, vec![0, 1, 3, 5, 7, 9, 10]);
    }
}
