//! 界面语言（中文 / English）和其他小设置，存在 settings.txt：
//! `lang: en|zh`（默认中文）、`monitor: on|off`（电脑弹出我按的键，默认关）。

use std::sync::atomic::{AtomicBool, Ordering};

pub const SETTINGS_FILE: &str = "settings.txt";

static EN: AtomicBool = AtomicBool::new(false);
static MONITOR: AtomicBool = AtomicBool::new(false);

pub fn monitor() -> bool {
    MONITOR.load(Ordering::Relaxed)
}

pub fn set_monitor(on: bool) {
    MONITOR.store(on, Ordering::Relaxed);
}

pub fn is_en() -> bool {
    EN.load(Ordering::Relaxed)
}

pub fn set_en(en: bool) {
    EN.store(en, Ordering::Relaxed);
}

/// 按当前语言二选一。
pub fn tr(zh: &'static str, en: &'static str) -> &'static str {
    if is_en() { en } else { zh }
}

/// 从 settings.txt 读语言；没有文件或读不懂就保持默认（中文）。
pub fn load() {
    if let Ok(text) = std::fs::read_to_string(SETTINGS_FILE) {
        for line in text.lines() {
            if let Some((k, v)) = line.split_once(':') {
                match k.trim() {
                    "lang" => set_en(v.trim().eq_ignore_ascii_case("en")),
                    "monitor" => set_monitor(v.trim().eq_ignore_ascii_case("on")),
                    _ => {}
                }
            }
        }
    }
}

pub fn save() -> std::io::Result<()> {
    std::fs::write(
        SETTINGS_FILE,
        format!("lang: {}\nmonitor: {}\n", if is_en() { "en" } else { "zh" }, if monitor() { "on" } else { "off" }),
    )
}

/// `tr!("中文", "English")`
macro_rules! tr {
    ($zh:literal, $en:literal) => {
        $crate::i18n::tr($zh, $en)
    };
}

/// `trf!("第 {n} 行", "line {n}", ...)`：两种语言的 format!
macro_rules! trf {
    ($zh:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::i18n::is_en() { format!($en $(, $a)*) } else { format!($zh $(, $a)*) }
    };
}

macro_rules! tprintln {
    ($zh:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::i18n::is_en() { println!($en $(, $a)*) } else { println!($zh $(, $a)*) }
    };
}

macro_rules! tprint {
    ($zh:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::i18n::is_en() { print!($en $(, $a)*) } else { print!($zh $(, $a)*) }
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn picks_language() {
        // 只测纯函数逻辑，不改全局状态（其他测试依赖默认中文）
        assert_eq!(super::tr("中", "en"), if super::is_en() { "en" } else { "中" });
    }
}
