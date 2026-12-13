//! 钢琴上方的 WS2812 灯带：键位几何 → 灯号映射，以及和 M5Stack 上 device/piano_leds.py 的串口通信。

use std::error::Error;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

use serialport::SerialPort;

/// 一个八度宽度（7 个白键 × 23.5 mm）。
const OCTAVE_MM: f64 = 164.5;

/// 键顶后沿处各键的中心位置（mm，从该八度 C 的左边缘算起）。
/// 后沿处 C–E 这一组（3 白 2 黑）平分成 5 份，F–B（4 白 3 黑）平分成 7 份——
/// 灯带贴在后沿，看到的正是这种分法。
fn pitch_class_center(pc: u8) -> (f64, f64) {
    let ce = 3.0 * 23.5 / 5.0; // 14.1
    let fb = 4.0 * 23.5 / 7.0; // 13.43
    match pc {
        0..=4 => (ce * (pc as f64 + 0.5), ce),
        _ => (3.0 * 23.5 + fb * ((pc - 5) as f64 + 0.5), fb),
    }
}

/// 某个 MIDI 音的键中心位置（mm，从 C0 左边缘算），以及它在后沿的宽度。
pub fn key_center_mm(note: u8) -> (f64, f64) {
    let octave = (note as f64 / 12.0).floor();
    let (c, w) = pitch_class_center(note % 12);
    (octave * OCTAVE_MM + c, w)
}

/// 两点校准：最低键、最高键分别正对着几号灯。
#[derive(Clone, Copy, Debug)]
pub struct Calib {
    pub low_note: u8,
    pub high_note: u8,
    pub low_led: f64,
    pub high_led: f64,
}

impl Default for Calib {
    /// 88 键（A0=21 … C8=108），176 颗灯的粗略默认值。装好后要用实测值替换。
    fn default() -> Self {
        Calib { low_note: 21, high_note: 108, low_led: 0.5, high_led: 175.0 }
    }
}

impl Calib {
    /// 这个键要点亮的灯：返回 (起点, 个数)。键外返回 None。
    pub fn leds_for(&self, note: u8) -> Option<(usize, usize)> {
        if note < self.low_note || note > self.high_note {
            return None;
        }
        let (lo, _) = key_center_mm(self.low_note);
        let (hi, _) = key_center_mm(self.high_note);
        let (c, w) = key_center_mm(note);
        let mm_per_led = (hi - lo) / (self.high_led - self.low_led);
        let idx = self.low_led + (c - lo) / mm_per_led;
        let half = 0.85 * (w / 2.0) / mm_per_led;
        let (mut a, mut b) = ((idx - half).ceil(), (idx + half).floor());
        if b < a {
            a = idx.round();
            b = a;
        }
        let a = a.max(0.0) as usize;
        Some((a, (b as usize).saturating_sub(a) + 1))
    }
}

pub type Rgb = (u8, u8, u8);

/// 和 M5 上的 piano_leds.py 通信。
pub struct Strip {
    port: Box<dyn SerialPort>,
    pub calib: Calib,
}

fn find_m5() -> Result<String, Box<dyn Error>> {
    // 和 M5code 的 m5tool 一样：按 USB 芯片找（CH9102 / CP210x）
    for p in serialport::available_ports()? {
        if let serialport::SerialPortType::UsbPort(u) = &p.port_type {
            if matches!((u.vid, u.pid), (0x1A86, 0x55D4) | (0x10C4, 0xEA60)) {
                return Ok(p.port_name);
            }
        }
    }
    Err("找不到 M5Stack（USB 没插？）".into())
}

impl Strip {
    /// 打开串口，停掉 M5 上正在跑的程序，启动 piano_leds.main()。
    pub fn start(calib: Calib) -> Result<Self, Box<dyn Error>> {
        let name = find_m5()?;
        let mut port = serialport::new(&name, 115_200).timeout(Duration::from_millis(100)).open()?;
        // DTR/RTS 在 M5 上接 EN/IO0，拉动会让它复位，保持释放
        port.write_data_terminal_ready(false)?;
        port.write_request_to_send(false)?;
        let mut s = Strip { port, calib };
        s.port.write_all(b"\r\x03\x03")?;
        std::thread::sleep(Duration::from_millis(300));
        s.drain();
        s.port.write_all(b"\r\x01")?;
        s.read_until("raw REPL; CTRL-B to exit", 5)?;
        s.port.write_all(b"import piano_leds\npiano_leds.main()\x04")?;
        s.read_until("PIANO_LEDS ready", 5)?;
        println!("M5 ({name}) 上的 piano_leds 已启动");
        Ok(s)
    }

    fn drain(&mut self) {
        let mut b = [0u8; 1024];
        while matches!(self.port.read(&mut b), Ok(n) if n > 0) {}
    }

    fn read_until(&mut self, marker: &str, secs: u64) -> Result<String, Box<dyn Error>> {
        let end = Instant::now() + Duration::from_secs(secs);
        let mut got = Vec::new();
        let mut b = [0u8; 256];
        while Instant::now() < end {
            if let Ok(n) = self.port.read(&mut b) {
                got.extend_from_slice(&b[..n]);
                let s = String::from_utf8_lossy(&got);
                if s.contains(marker) {
                    return Ok(s.into_owned());
                }
                if s.contains("Traceback") || s.contains("ImportError") {
                    return Err(format!("M5 报错：{s}（/flash/piano_leds.py 装了吗？）").into());
                }
            }
        }
        Err(format!("等不到 {marker:?}，收到：{:?}", String::from_utf8_lossy(&got)).into())
    }

    fn send(&mut self, line: &str) -> Result<(), Box<dyn Error>> {
        self.port.write_all(line.as_bytes())?;
        self.port.write_all(b"\n")?;
        Ok(())
    }

    pub fn brightness(&mut self, b: u8) -> Result<(), Box<dyn Error>> {
        self.send(&format!("B {b}"))
    }

    /// 直接按灯号整帧显示。
    pub fn show_leds(&mut self, leds: &[(usize, usize, Rgb)]) -> Result<(), Box<dyn Error>> {
        let mut out = String::from("C\n");
        for (s, n, (r, g, b)) in leds {
            out += &format!("R {s} {n} {r:02X}{g:02X}{b:02X}\n");
        }
        out += "S\n";
        self.port.write_all(out.as_bytes())?;
        Ok(())
    }

    /// 按 MIDI 音整帧显示：只亮列出的键，其余全黑。
    pub fn show_keys(&mut self, keys: &[(u8, Rgb)]) -> Result<(), Box<dyn Error>> {
        let leds: Vec<_> = keys
            .iter()
            .filter_map(|&(n, c)| self.calib.leds_for(n).map(|(s, k)| (s, k, c)))
            .collect();
        self.show_leds(&leds)
    }

    pub fn quit(mut self) -> Result<(), Box<dyn Error>> {
        self.send("Q")?;
        let _ = self.read_until("PIANO_LEDS bye", 2);
        self.port.write_all(b"\x02")?; // 退出 raw REPL
        Ok(())
    }
}

/// 灯带测试：逐键走一遍，再显示一个分层示例（C 调 Dm7 dorian）。
pub fn test() -> Result<(), Box<dyn Error>> {
    let mut s = Strip::start(Calib::default())?;
    s.brightness(80)?;
    println!("逐键走一遍 A0 → C8 ……");
    for n in 21..=108u8 {
        s.show_keys(&[(n, (0, 80, 255))])?;
        std::thread::sleep(Duration::from_millis(60));
    }
    println!("分层示例：Dm7 dorian（和弦音亮黄、张力音暗蓝、避免音红）");
    let bright = (255, 160, 0);
    let dim = (0, 20, 60);
    let warn = (120, 0, 0);
    let mut keys = Vec::new();
    for oct in [48u8, 60, 72] {
        for (pc, c) in [(2, bright), (5, bright), (9, bright), (0, bright), (4, dim), (7, dim), (11, warn)] {
            keys.push((oct + pc, c));
        }
    }
    s.show_keys(&keys)?;
    std::thread::sleep(Duration::from_secs(5));
    s.quit()?;
    println!("完成。重启 M5 就回到桌宠。");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_gets_leds_and_they_do_not_overlap() {
        let c = Calib::default();
        let mut last_end = 0usize;
        for n in 21..=108u8 {
            let (s, k) = c.leds_for(n).unwrap();
            assert!(k >= 1 && k <= 3, "note {n}: {k} leds");
            assert!(n == 21 || s >= last_end, "note {n} overlaps previous");
            last_end = s + k;
        }
        assert!(last_end <= 177);
    }
}
