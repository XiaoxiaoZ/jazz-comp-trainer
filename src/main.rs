//! 第一步：确认 MIDI 硬件被识别，并打印按键。
//!
//! 用法：
//!   cargo run                         列出所有 MIDI 输入/输出端口
//!   cargo run -- monitor [端口号]     监听输入端口，打印 note on/off（回车退出）
//!   cargo run -- monitor [端口号] 20  监听 20 秒后自动退出

#[macro_use]
mod i18n;
mod arrange;
mod audio;
mod bass;
mod ble;
mod ble_midi;
mod strip;
mod chart;
mod gui;
mod theory;
mod voicing;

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
    let input = MidiInput::new("jazz-comp-trainer-list-in")?;
    let output = MidiOutput::new("jazz-comp-trainer-list-out")?;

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
    let mut input = MidiInput::new("jazz-comp-trainer-monitor")?;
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
        "jazz-comp-trainer-in",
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

fn wait_enter(prompt: &str) -> Result<(), Box<dyn Error>> {
    print!("{prompt}");
    std::io::stdout().flush()?;
    stdin().read_line(&mut String::new())?;
    Ok(())
}

/// 往琴的 MIDI 输出口发音符，逐步观察哪种消息能点亮键灯。
fn lights(from_channel: Option<u8>) -> Result<(), Box<dyn Error>> {
    let output = MidiOutput::new("jazz-comp-trainer-lights")?;
    let ports = output.ports();
    let port = ports
        .iter()
        .find(|p| output.port_name(p).map_or(false, |n| n.contains("EASYPLAY")))
        .ok_or("没找到名字含 EASYPLAY 的输出端口")?;
    println!("输出端口: {}", output.port_name(port)?);
    let mut out = output.connect(port, "jazz-comp-trainer-lights-out")?;

    // 同时监听输入，看琴会不会回发什么
    let mut input = MidiInput::new("jazz-comp-trainer-lights-in")?;
    input.ignore(Ignore::TimeAndActiveSense);
    let in_port = input
        .ports()
        .into_iter()
        .find(|p| input.port_name(p).map_or(false, |n| n.contains("EASYPLAY")));
    let _in_conn = match in_port {
        Some(p) => Some(input.connect(
            &p,
            "jazz-comp-trainer-lights-in",
            |_, msg, _| {
                if let Some(text) = describe(msg) {
                    println!("    <- 琴回发: {text}");
                }
            },
            (),
        )?),
        None => None,
    };

    let mut send = |bytes: &[u8]| -> Result<(), Box<dyn Error>> {
        out.send(bytes)?;
        Ok(())
    };
    let on = |ch: u8, n: u8, v: u8| [0x90 | (ch - 1), n, v];
    let off = |ch: u8, n: u8| [0x80 | (ch - 1), n, 0];
    let pause = |ms| std::thread::sleep(Duration::from_millis(ms));

    println!("\n每一步发出后看琴上的灯，按回车进入下一步。记下哪几步亮了、什么颜色。\n");

    let held = [
        ("1. ch16  C5 vel127", 16, &[72u8][..], 127),
        ("2. ch1   C5 vel127", 1, &[72][..], 127),
        ("3. ch16  C5 vel1", 16, &[72][..], 1),
        ("4. ch16  C5 vel40", 16, &[72][..], 40),
        ("5. ch16  C5 vel80", 16, &[72][..], 80),
        ("6. ch16  Cmaj7 (C5 E5 G5 B5) vel127", 16, &[72, 76, 79, 83][..], 127),
    ];
    // 给了起始通道就跳过 1–6 步，直接从第 7 步该通道开始
    let first_ch = from_channel.unwrap_or(1).clamp(1, 16);
    let held = if from_channel.is_some() { &held[..0] } else { &held[..] };
    for &(label, ch, notes, vel) in held {
        for &n in notes {
            send(&on(ch, n, vel))?;
        }
        wait_enter(&format!("{label}  —— 亮了吗？回车继续 "))?;
        for &n in notes {
            send(&off(ch, n))?;
        }
        pause(200);
    }

    println!("7. 逐个通道 {first_ch}..16 发 C5，每个 1 秒：");
    for ch in first_ch..=16u8 {
        if ch == 10 {
            // EasyPlay2 Pro 收到 ch10 的 Note On 会从 USB 掉线（已复现 2 次）
            println!("   ch10 跳过（会让琴掉线）");
            continue;
        }
        println!("   ch{ch}");
        send(&on(ch, 72, 127))?;
        pause(1000);
        send(&off(ch, 72))?;
    }

    wait_enter("8. 准备扫音 MIDI 36..96（ch16），回车开始 ")?;
    for n in 36..=96u8 {
        println!("   {:<4} ({n})", note_name(n));
        send(&on(16, n, 127))?;
        pause(250);
        send(&off(16, n))?;
    }

    // 收尾：所有通道 All Notes Off
    for ch in 1..=16u8 {
        send(&[0xB0 | (ch - 1), 123, 0])?;
    }
    println!("\n测试结束。");
    Ok(())
}

fn main() {
    // 双击 exe 或从快捷方式启动时，工作目录可能不是程序所在目录；谱、音色库、设置都按相对路径找，
    // 所以当前目录里没有 charts/ 而程序旁边有时，切到程序目录。
    if !std::path::Path::new("charts").is_dir() {
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())) {
            if dir.join("charts").is_dir() {
                let _ = std::env::set_current_dir(dir);
            }
        }
    }
    i18n::load();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        hide_own_console();
    }
    let result = match args.first().map(String::as_str) {
        Some("monitor") => monitor(
            args.get(1).and_then(|s| s.parse().ok()),
            args.get(2).and_then(|s| s.parse().ok()),
        ),
        Some("ble-scan") => tokio::runtime::Runtime::new()
            .map_err(|e| e.into())
            .and_then(|rt| rt.block_on(ble::scan(args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10)))),
        Some("ble-listen") => tokio::runtime::Runtime::new()
            .map_err(|e| e.into())
            .and_then(|rt| rt.block_on(ble::listen(args.get(1).and_then(|s| s.parse().ok()), false))),
        Some("ble-guided") => tokio::runtime::Runtime::new()
            .map_err(|e| e.into())
            .and_then(|rt| rt.block_on(ble::listen(None, true))),
        Some("ble-midi") => {
            // 测试图形界面用的蓝牙 MIDI 输入：连上后打印收到的消息，按回车退出
            let input = ble_midi::start(|m| println!("  {m:02X?}"), || {});
            let watch = std::thread::spawn({
                let state = input.state.clone();
                move || {
                    let mut last = None;
                    loop {
                        let s = state.lock().unwrap().clone();
                        if last.as_ref() != Some(&s) {
                            println!("[{s:?}]");
                            last = Some(s.clone());
                        }
                        if matches!(s, ble_midi::BleState::Failed(_) | ble_midi::BleState::Closed) {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                }
            });
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            input.stop();
            let _ = watch.join();
            Ok(())
        }
        Some("ble-info") => tokio::runtime::Runtime::new()
            .map_err(|e| e.into())
            .and_then(|rt| rt.block_on(ble::device_info())),
        Some("ble-light-probe") => tokio::runtime::Runtime::new()
            .map_err(|e| e.into())
            .and_then(|rt| rt.block_on(ble::light_toggle_probe())),
        Some("ble-light-read") => tokio::runtime::Runtime::new()
            .map_err(|e| e.into())
            .and_then(|rt| rt.block_on(ble::light_read_probe())),
        Some("strip-test") => strip::test(),
        Some("play") => arrange::play_cmd(&args[1..]),
        None => gui::run(None),
        Some("gui") => gui::run(args.get(1).cloned()),
        Some("ports") => list_ports(),
        Some("chart") => match args.get(1) {
            Some(p) => chart::print_chart(p),
            None => Err(tr!("用法：jazz-comp-trainer chart <和弦谱文件>", "usage: jazz-comp-trainer chart <chart file>").into()),
        },
        Some("lights") => lights(args.get(1).and_then(|s| s.parse().ok())),
        _ => list_ports(),
    };
    if let Err(e) = result {
        eprintln!("错误: {e}");
        std::process::exit(1);
    }
}

/// 双击 exe 打开图形界面时，Windows 会顺带开一个空的控制台窗口；只有这个窗口是本程序独占的
/// （不是从命令行启动的）才把它关掉，命令行里运行时输出照常。
#[cfg(windows)]
fn hide_own_console() {
    unsafe extern "system" {
        fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
        fn FreeConsole() -> i32;
    }
    let mut ids = [0u32; 4];
    // SAFETY: 传入的缓冲区长度和实际一致；两个都是 kernel32 的普通调用
    unsafe {
        if GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) == 1 {
            FreeConsole();
        }
    }
}

#[cfg(not(windows))]
fn hide_own_console() {}
