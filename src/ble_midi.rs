//! 图形界面用的蓝牙 MIDI 输入：后台线程扫描并连接 BLE-MIDI 设备（比如 EasyPlay 的 `EP2-MIDI-xxxx`），
//! 把收到的包拆成普通 MIDI 消息交给回调。只订阅 MIDI 数据特征，不写入任何东西。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use btleplug::api::{Central, Manager as _, Peripheral as _, ScanFilter};
use btleplug::platform::Manager;
use uuid::Uuid;

const BLE_MIDI_SERVICE: Uuid = Uuid::from_u128(0x03b80e5a_ede8_4b33_a751_6ce34ec4c700);
const BLE_MIDI_CHAR: Uuid = Uuid::from_u128(0x7772e5db_3868_4112_a1a9_f2669d106bf3);

/// 把一个 BLE-MIDI 包拆成 MIDI 消息（音符、控制器等通道消息和实时消息；SysEx 跳过）。
/// 包格式：头字节（最高位 1）+ 若干个 [时间戳字节] [状态字节] 数据…，支持沿用状态（running status）。
pub fn parse_packet(pkt: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if pkt.len() < 2 || pkt[0] & 0x80 == 0 {
        return out;
    }
    let mut i = 1;
    let mut running: Option<u8> = None;
    let mut in_sysex = false;
    while i < pkt.len() {
        let b = pkt[i];
        if in_sysex {
            if b == 0xF7 {
                in_sysex = false;
            }
            i += 1;
            continue;
        }
        if b & 0x80 != 0 {
            // 时间戳，后面可能跟状态字节，也可能直接是沿用状态的数据
            i += 1;
            let Some(&s) = pkt.get(i) else { break };
            if s & 0x80 != 0 {
                i += 1;
                match s {
                    0xF0 => in_sysex = true,
                    0xF8..=0xFF => out.push(vec![s]),
                    0xF1..=0xF7 => running = None, // 系统公共消息：不需要，数据字节在下面被跳过
                    _ => running = Some(s),
                }
                continue;
            }
        }
        let Some(s) = running else {
            i += 1;
            continue;
        };
        let n = if matches!(s & 0xF0, 0xC0 | 0xD0) { 1 } else { 2 };
        if i + n > pkt.len() || pkt[i..i + n].iter().any(|x| x & 0x80 != 0) {
            // 数据不完整：剩下的要么被截断，要么下一个是时间戳，交给循环处理
            if pkt[i] & 0x80 == 0 {
                i += 1;
            }
            continue;
        }
        let mut m = vec![s];
        m.extend_from_slice(&pkt[i..i + n]);
        out.push(m);
        i += n;
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub enum BleState {
    Scanning,
    Connected(String),
    Failed(String),
    Closed,
}

/// 一个正在运行的蓝牙输入。丢掉它（或调 `stop`）就会断开。
pub struct BleInput {
    stop: Arc<AtomicBool>,
    pub state: Arc<Mutex<BleState>>,
}

impl BleInput {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for BleInput {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 启动后台线程：扫描最多 15 秒，连上第一个带 BLE-MIDI 服务的设备，收到消息就调 `on_msg`。
/// 状态有变化时调 `on_change`（界面用它刷新）。
pub fn start(
    on_msg: impl Fn(&[u8]) + Send + 'static,
    on_change: impl Fn() + Send + 'static,
) -> BleInput {
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new(BleState::Scanning));
    let (st, sp) = (state.clone(), stop.clone());
    std::thread::spawn(move || {
        let set = |s: BleState| {
            *st.lock().unwrap() = s;
            on_change();
        };
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => return set(BleState::Failed(e.to_string())),
        };
        let res = rt.block_on(run(&sp, &on_msg, &set));
        set(match res {
            Ok(()) => BleState::Closed,
            Err(e) => BleState::Failed(e),
        });
    });
    BleInput { stop, state }
}

async fn run(stop: &AtomicBool, on_msg: &impl Fn(&[u8]), set: &impl Fn(BleState)) -> Result<(), String> {
    use futures::StreamExt;
    let e = |e: btleplug::Error| e.to_string();

    let manager = Manager::new().await.map_err(e)?;
    let adapter = manager
        .adapters()
        .await
        .map_err(e)?
        .into_iter()
        .next()
        .ok_or_else(|| tr!("没有蓝牙适配器", "no Bluetooth adapter").to_string())?;
    adapter.start_scan(ScanFilter::default()).await.map_err(e)?;
    let mut found = None;
    for _ in 0..30 {
        if stop.load(Ordering::Relaxed) {
            let _ = adapter.stop_scan().await;
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        for p in adapter.peripherals().await.map_err(e)? {
            if let Ok(Some(props)) = p.properties().await {
                let name = props.local_name.clone().unwrap_or_default();
                let n = name.to_uppercase();
                if props.services.contains(&BLE_MIDI_SERVICE) || n.starts_with("EP2-MIDI") || n.contains("EASYPLAY") {
                    found = Some((name, p));
                    break;
                }
            }
        }
        if found.is_some() {
            break;
        }
    }
    let _ = adapter.stop_scan().await;
    let (name, p) = found.ok_or_else(|| {
        tr!(
            "没找到蓝牙 MIDI 设备（琴开机了吗？是不是还连着手机？）",
            "No Bluetooth MIDI device found (is it on? still connected to a phone?)"
        )
        .to_string()
    })?;
    p.connect().await.map_err(e)?;
    p.discover_services().await.map_err(e)?;
    let ch = p
        .characteristics()
        .into_iter()
        .find(|c| c.uuid == BLE_MIDI_CHAR)
        .ok_or_else(|| tr!("这个设备没有 MIDI 数据特征", "this device has no MIDI data characteristic").to_string())?;
    p.subscribe(&ch).await.map_err(e)?;
    let mut stream = p.notifications().await.map_err(e)?;
    set(BleState::Connected(if name.is_empty() { "BLE MIDI".into() } else { name }));

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match tokio::time::timeout(Duration::from_millis(200), stream.next()).await {
            Ok(Some(n)) if n.uuid == BLE_MIDI_CHAR => {
                for m in parse_packet(&n.value) {
                    on_msg(&m);
                }
            }
            Ok(Some(_)) => {}
            Ok(None) => {
                return Err(tr!("蓝牙连接断了", "Bluetooth connection lost").to_string());
            }
            Err(_) => {
                // 超时只是为了定期检查要不要停；顺便看看还连着没有
                if !p.is_connected().await.unwrap_or(false) {
                    return Err(tr!("蓝牙连接断了", "Bluetooth connection lost").to_string());
                }
            }
        }
    }
    let _ = p.disconnect().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse_packet;

    #[test]
    fn single_note() {
        // EasyPlay 按键：头 + 时间戳 + 90 3C 7F
        assert_eq!(parse_packet(&[0x80, 0x80, 0x90, 0x3C, 0x7F]), vec![vec![0x90, 0x3C, 0x7F]]);
    }

    #[test]
    fn several_messages_with_timestamps() {
        let p = [0x80, 0x81, 0x90, 60, 127, 0x82, 0x80, 60, 0];
        assert_eq!(parse_packet(&p), vec![vec![0x90, 60, 127], vec![0x80, 60, 0]]);
    }

    #[test]
    fn running_status() {
        // 沿用状态：后面的音符不再写 90，可以带也可以不带时间戳
        let p = [0x80, 0x80, 0x90, 60, 127, 64, 127, 0x83, 67, 127];
        assert_eq!(parse_packet(&p), vec![vec![0x90, 60, 127], vec![0x90, 64, 127], vec![0x90, 67, 127]]);
    }

    #[test]
    fn program_change_has_one_data_byte() {
        let p = [0x80, 0x80, 0xC0, 5, 0x80, 0xB0, 64, 127];
        assert_eq!(parse_packet(&p), vec![vec![0xC0, 5], vec![0xB0, 64, 127]]);
    }

    #[test]
    fn skips_sysex_and_bad_packets() {
        let p = [0x80, 0x80, 0xF0, 1, 2, 3, 0x80, 0xF7, 0x80, 0x90, 60, 100];
        assert_eq!(parse_packet(&p), vec![vec![0x90, 60, 100]]);
        assert!(parse_packet(&[0x10, 0x90, 60, 100]).is_empty()); // 头字节不对
        assert!(parse_packet(&[0x80, 0x80, 0x90, 60]).is_empty()); // 截断
    }
}
