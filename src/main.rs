//! 第一步：确认 MIDI 硬件被识别，并打印按键。
//!
//! 用法：
//!   cargo run                         列出所有 MIDI 输入/输出端口
//!   cargo run -- monitor [端口号]     监听输入端口，打印 note on/off（回车退出）
//!   cargo run -- monitor [端口号] 20  监听 20 秒后自动退出

use std::error::Error;
use std::io::{stdin, Write};
use std::time::Duration;

use midir::{Ignore, MidiInput, MidiOutput};

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

fn note_name(n: u8) -> String {
    // MIDI 60 = C4
    format!("{}{}", NOTE_NAMES[(n % 12) as usize], n as i32 / 12 - 1)
}

fn list_ports() -> Result<(), Box<dyn Error>> {
    let input = MidiInput::new("jazz-practice-list-in")?;
    let output = MidiOutput::new("jazz-practice-list-out")?;

    let in_ports = input.ports();
    println!("MIDI 输入端口 ({} 个):", in_ports.len());
    for (i, p) in in_ports.iter().enumerate() {
        println!("  [{i}] {}", input.port_name(p)?);
    }

    let out_ports = output.ports();
    println!("MIDI 输出端口 ({} 个):", out_ports.len());
    for (i, p) in out_ports.iter().enumerate() {
        println!("  [{i}] {}", output.port_name(p)?);
    }
    Ok(())
}

fn describe(msg: &[u8]) -> Option<String> {
    let status = *msg.first()?;
    let ch = (status & 0x0F) + 1;
    match (status & 0xF0, msg.get(1), msg.get(2)) {
        // velocity 0 的 note on 按惯例等于 note off
        (0x90, Some(&n), Some(&v)) if v > 0 => {
            Some(format!("ON   {:<4} ({n:3})  vel {v:3}  ch{ch}", note_name(n)))
        }
        (0x90, Some(&n), Some(_)) | (0x80, Some(&n), Some(_)) => {
            Some(format!("OFF  {:<4} ({n:3})           ch{ch}", note_name(n)))
        }
        (0xB0, Some(&cc), Some(&v)) => Some(format!("CC   {cc:3} = {v:3}           ch{ch}")),
        // 其它消息原样打出来，方便摸清设备发了什么
        _ => Some(format!(
            "RAW  {}",
            msg.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
        )),
    }
}

fn monitor(port_index: Option<usize>, seconds: Option<u64>) -> Result<(), Box<dyn Error>> {
    let mut input = MidiInput::new("jazz-practice-monitor")?;
    // 只忽略 clock 和 active sensing（会刷屏）；sysex 保留，设备可能用它通信
    input.ignore(Ignore::TimeAndActiveSense);

    let ports = input.ports();
    if ports.is_empty() {
        return Err("没有找到 MIDI 输入端口".into());
    }
    let idx = port_index.unwrap_or(0);
    let port = ports
        .get(idx)
        .ok_or_else(|| format!("端口号 {idx} 不存在（共 {} 个）", ports.len()))?;
    let name = input.port_name(port)?;

    let _conn = input.connect(
        port,
        "jazz-practice-in",
        |stamp_us, msg, _| {
            if let Some(text) = describe(msg) {
                println!("{:>10.3}s  {text}", stamp_us as f64 / 1e6);
                let _ = std::io::stdout().flush();
            }
        },
        (),
    )?;

    match seconds {
        Some(s) => {
            println!("正在监听 [{idx}] {name}，{s} 秒后退出……");
            std::thread::sleep(Duration::from_secs(s));
        }
        None => {
            println!("正在监听 [{idx}] {name}，按回车退出……");
            let mut line = String::new();
            stdin().read_line(&mut line)?;
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("monitor") => monitor(
            args.get(1).and_then(|s| s.parse().ok()),
            args.get(2).and_then(|s| s.parse().ok()),
        ),
        _ => list_ports(),
    };
    if let Err(e) = result {
        eprintln!("错误: {e}");
        std::process::exit(1);
    }
}
