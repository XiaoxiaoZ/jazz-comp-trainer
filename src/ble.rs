//! 蓝牙只读探查：扫描附近的 BLE 设备，连上 EasyPlay，列出全部 GATT 服务/特征，
//! 只读取标了 READ 的特征。不写入任何东西。

use std::error::Error;
use std::time::Duration;

use btleplug::api::{Central, CharPropFlags, Manager as _, Peripheral as _, ScanFilter};
use btleplug::platform::{Manager, Peripheral};
use uuid::Uuid;

const BLE_MIDI_SERVICE: Uuid = Uuid::from_u128(0x03b80e5a_ede8_4b33_a751_6ce34ec4c700);

fn known(uuid: &Uuid) -> &'static str {
    // 只认几个常见的 16-bit 标准 UUID，其余按 128-bit 原样显示
    let s = uuid.to_string();
    let short = if s.ends_with("-0000-1000-8000-00805f9b34fb") { &s[4..8] } else { "" };
    match short {
        "1800" => "Generic Access",
        "1801" => "Generic Attribute",
        "180a" => "Device Information",
        "180f" => "Battery",
        "2a00" => "Device Name",
        "2a01" => "Appearance",
        "2a19" => "Battery Level",
        "2a24" => "Model Number",
        "2a25" => "Serial Number",
        "2a26" => "Firmware Revision",
        "2a27" => "Hardware Revision",
        "2a28" => "Software Revision",
        "2a29" => "Manufacturer Name",
        "2a50" => "PnP ID",
        _ if *uuid == BLE_MIDI_SERVICE => "BLE-MIDI 服务",
        _ if s == "7772e5db-3868-4112-a1a9-f2669d106bf3" => "BLE-MIDI 数据特征",
        _ if short.is_empty() => "★ 自定义（厂商私有）",
        _ => "",
    }
}

fn show_bytes(b: &[u8]) -> String {
    let hex = b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ");
    let text: String = b
        .iter()
        .map(|&c| if (0x20..0x7f).contains(&c) { c as char } else { '.' })
        .collect();
    format!("{hex}  |{text}|")
}

fn looks_like_easyplay(name: &str, services: &[Uuid]) -> bool {
    let n = name.to_uppercase();
    n.starts_with("EP") || n.contains("EASYPLAY") || n.contains("CUBY") || services.contains(&BLE_MIDI_SERVICE)
}

async fn dump(p: &Peripheral) -> Result<(), Box<dyn Error>> {
    println!("  连接中……");
    p.connect().await?;
    p.discover_services().await?;
    for svc in p.services() {
        println!("\n  服务 {}  {}", svc.uuid, known(&svc.uuid));
        for ch in &svc.characteristics {
            println!("    特征 {}  [{:?}]  {}", ch.uuid, ch.properties, known(&ch.uuid));
            for d in &ch.descriptors {
                println!("      描述符 {}", d.uuid);
            }
            if ch.properties.contains(CharPropFlags::READ) {
                match p.read(ch).await {
                    Ok(v) => println!("      读到: {}", show_bytes(&v)),
                    Err(e) => println!("      读取失败: {e}"),
                }
            }
        }
    }
    p.disconnect().await?;
    println!("\n  已断开。");
    Ok(())
}

/// 只订阅通知（不写入）：连上琴，打印 BLE-MIDI 和厂商私有特征上琴主动发出的数据。
const GUIDED_STEPS: &[&str] = &[
    "什么都别动（基准）",
    "在菜单里把灯【关掉】",
    "在菜单里把灯【打开】",
    "只转【左】旋钮几格",
    "只转【右】旋钮几格",
    "按一次 Shortcut 键（切灯效）",
    "再按一次 Shortcut 键",
    "按几个琴键",
];

/// 引导式监听：一步一个操作，回车进入下一步；私有包全文打印，MIDI 只计数。
async fn guided_session(
    p: &Peripheral,
    labels: &std::collections::HashMap<Uuid, &'static str>,
) -> Result<(), Box<dyn Error>> {
    use futures::StreamExt;
    use std::sync::{Arc, Mutex};

    // 后台收通知，放进共享缓冲
    let buf: Arc<Mutex<Vec<(&'static str, Vec<u8>)>>> = Arc::default();
    let mut stream = p.notifications().await?;
    let labels = labels.clone();
    let sink = buf.clone();
    tokio::spawn(async move {
        while let Some(n) = stream.next().await {
            let l = labels.get(&n.uuid).copied().unwrap_or("?");
            sink.lock().unwrap().push((l, n.value));
        }
    });

    // 回车用阻塞线程读，通过通道送回
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || loop {
        let mut s = String::new();
        if std::io::stdin().read_line(&mut s).is_err() || tx.send(()).is_err() {
            break;
        }
    });

    let mut log = String::new();
    println!("\n每步：先看提示 → 在琴上做 → 回到这里按回车。\n");
    for (i, step) in GUIDED_STEPS.iter().enumerate() {
        println!("第 {} 步：{step}，做完按回车", i + 1);
        buf.lock().unwrap().clear();
        rx.recv().await;
        tokio::time::sleep(Duration::from_millis(300)).await; // 收尾的包
        let got: Vec<_> = std::mem::take(&mut *buf.lock().unwrap());
        let midi = got.iter().filter(|(l, _)| *l == "MIDI").count();
        let mut text = format!("== 第 {} 步：{step}  （MIDI 包 {midi} 个）\n", i + 1);
        for (l, v) in got.iter().filter(|(l, _)| *l != "MIDI") {
            text += &format!("   [{l}] {}\n", show_bytes(v));
        }
        print!("{text}");
        log += &text;
    }
    let path = format!("ble-guided-{}.txt", std::process::id());
    std::fs::write(&path, &log)?;
    println!("\n结果已存到 {path}");
    p.disconnect().await?;
    Ok(())
}

pub async fn listen(seconds: Option<u64>, guided: bool) -> Result<(), Box<dyn Error>> {
    use futures::StreamExt;

    let manager = Manager::new().await?;
    let adapter = manager.adapters().await?.into_iter().next().ok_or("没有蓝牙适配器")?;
    adapter.start_scan(ScanFilter::default()).await?;
    let mut found = None;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        for p in adapter.peripherals().await? {
            if let Some(props) = p.properties().await? {
                let name = props.local_name.clone().unwrap_or_default();
                if looks_like_easyplay(&name, &props.services) {
                    found = Some((name, p));
                }
            }
        }
        if found.is_some() {
            break;
        }
    }
    adapter.stop_scan().await?;
    let (name, p) = found.ok_or("没找到 EasyPlay")?;
    println!("连接 {name} ……");
    p.connect().await?;
    p.discover_services().await?;

    let mut labels = std::collections::HashMap::new();
    for ch in p.characteristics() {
        if ch.properties.contains(CharPropFlags::NOTIFY) || ch.properties.contains(CharPropFlags::INDICATE) {
            if known(&ch.service_uuid) == "Generic Attribute" {
                continue; // Service Changed 由 Windows 自己占用，订阅会被拒绝
            }
            let label = if ch.service_uuid == BLE_MIDI_SERVICE { "MIDI" } else { "私有" };
            match p.subscribe(&ch).await {
                Ok(()) => {
                    println!("已订阅 [{label}] {}", ch.uuid);
                    labels.insert(ch.uuid, label);
                }
                Err(e) => println!("订阅失败 [{label}] {}: {e}", ch.uuid),
            }
        }
    }

    if guided {
        return guided_session(&p, &labels).await;
    }

    let start = std::time::Instant::now();
    let mut stream = p.notifications().await?;
    let printer = async {
        while let Some(n) = stream.next().await {
            let label = labels.get(&n.uuid).copied().unwrap_or("?");
            println!("{:>8.3}s [{label}] {}", start.elapsed().as_secs_f64(), show_bytes(&n.value));
        }
    };
    match seconds {
        Some(s) => {
            println!("监听 {s} 秒：按键、切模式、开关灯、转旋钮……");
            let _ = tokio::time::timeout(Duration::from_secs(s), printer).await;
        }
        None => {
            println!("开始监听（Ctrl+C 退出）：按键、切模式、开关灯、转旋钮……");
            printer.await;
        }
    }
    p.disconnect().await?;
    Ok(())
}

pub async fn scan(seconds: u64) -> Result<(), Box<dyn Error>> {
    let manager = Manager::new().await?;
    let adapter = manager
        .adapters()
        .await?
        .into_iter()
        .next()
        .ok_or("没有蓝牙适配器")?;
    println!("扫描 {seconds} 秒……");
    adapter.start_scan(ScanFilter::default()).await?;
    tokio::time::sleep(Duration::from_secs(seconds)).await;
    adapter.stop_scan().await?;

    let mut targets = Vec::new();
    for p in adapter.peripherals().await? {
        let Some(props) = p.properties().await? else { continue };
        let name = props.local_name.clone().unwrap_or_default();
        let hit = looks_like_easyplay(&name, &props.services);
        if name.is_empty() && !hit {
            continue; // 无名设备太多，跳过
        }
        println!(
            "{} {:<24} {}  rssi {:?}  广播服务 {:?}",
            if hit { "→" } else { " " },
            name,
            props.address,
            props.rssi,
            props.services
        );
        for (id, data) in &props.manufacturer_data {
            println!("      厂商数据 0x{id:04X}: {}", show_bytes(data));
        }
        if hit {
            targets.push((name, p));
        }
    }

    if targets.is_empty() {
        println!("\n没找到 EasyPlay。确认琴开着蓝牙、没被手机等其他设备连着。");
    }
    for (name, p) in targets {
        println!("\n==== {name} ====");
        if let Err(e) = dump(&p).await {
            println!("  出错: {e}");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 私有协议（见 captures/2026-12-13-private-protocol.md）
// 写入只放行白名单里的命令；OTA（0xB3/1）等一律不发。

const PRIV_SERVICE: Uuid = Uuid::from_u128(0xfedcba98_7654_3210_f0de_bc9a78563412);
const PRIV_CHAR: Uuid = Uuid::from_u128(0xddeeff12_3456_7890_8967_452301efcdab);

/// 允许发送的命令：读设备信息；以及把琴自己上报过的灯开关设置原样发回（0xB4/6，01 0F 00|64）。
fn allowed(cmd_type: u8, cmd: u8, payload: &[u8]) -> bool {
    match (cmd_type, cmd) {
        (0xB1, 1) => payload.is_empty(),
        // 只碰设置项 0x0F（灯开关），值只能是 00 或 64
        (0xB4, 6) => matches!(
            payload,
            [0x01 | 0x00 | 0x02, 0x0F, 0x00 | 0x64] | [0x0F, 0x00 | 0x64] | [0x01 | 0x02, 0x0F]
        ),
        _ => false,
    }
}

pub fn crc8(b: &[u8]) -> u8 {
    let mut s: u8 = 0;
    for &x in b {
        s ^= x;
        for _ in 0..8 {
            s = if s & 0x80 != 0 { (s << 1) ^ 0x07 } else { s << 1 };
        }
    }
    s
}

/// 按官方页面的方式组帧（App→设备，方向 0x12）。
pub fn build_frame(seq: u8, cmd_type: u8, cmd: u8, need_ack: bool, payload: &[u8]) -> Vec<u8> {
    let len = 14 + payload.len();
    let mut h = vec![0u8; len + 1];
    h[0] = 0x55;
    h[1] = 0x01;
    h[2] = 0xA6;
    h[3] = seq;
    h[4..8].copy_from_slice(&(len as u32).to_le_bytes());
    h[9] = 0x12;
    h[10] = cmd_type;
    h[11] = cmd;
    h[12] = if need_ack { 3 } else { 2 };
    h[14..len].copy_from_slice(payload);
    h[8] = crc8(&h[0..8]);
    h[len] = crc8(&h[0..len]);
    h
}

fn cstr(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).trim().to_string()
}

async fn connect_easyplay() -> Result<(String, Peripheral), Box<dyn Error>> {
    let manager = Manager::new().await?;
    let adapter = manager.adapters().await?.into_iter().next().ok_or("没有蓝牙适配器")?;
    adapter.start_scan(ScanFilter::default()).await?;
    let mut found = None;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        for p in adapter.peripherals().await? {
            if let Some(props) = p.properties().await? {
                let name = props.local_name.clone().unwrap_or_default();
                if looks_like_easyplay(&name, &props.services) {
                    found = Some((name, p));
                }
            }
        }
        if found.is_some() {
            break;
        }
    }
    adapter.stop_scan().await?;
    let (name, p) = found.ok_or("没找到 EasyPlay")?;
    println!("连接 {name} ……");
    p.connect().await?;
    p.discover_services().await?;
    Ok((name, p))
}

/// 发一条白名单里的请求，收 3 秒内私有特征上的全部回包并打印。
async fn priv_request(p: &Peripheral, seq: u8, cmd_type: u8, cmd: u8, payload: &[u8]) -> Result<Vec<Vec<u8>>, Box<dyn Error>> {
    use btleplug::api::WriteType;
    use futures::StreamExt;

    if !allowed(cmd_type, cmd, payload) {
        return Err(format!("命令 0x{cmd_type:02X}/{cmd} 不在白名单里，拒绝发送").into());
    }
    let ch = p
        .characteristics()
        .into_iter()
        .find(|c| c.uuid == PRIV_CHAR && c.service_uuid == PRIV_SERVICE)
        .ok_or("琴上没有私有特征")?;
    if let Err(e) = p.subscribe(&ch).await {
        println!("（订阅提示：{e}）");
    }
    let mut stream = p.notifications().await?;

    let frame = build_frame(seq, cmd_type, cmd, true, payload);
    println!("发送 -> {}", show_bytes(&frame));
    p.write(&ch, &frame, WriteType::WithResponse).await?;

    let mut got = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(n) = stream.next().await {
            if n.uuid == PRIV_CHAR {
                println!("收到 <- {}", show_bytes(&n.value));
                got.push(n.value);
            }
        }
    })
    .await;
    Ok(got)
}

/// 读设备信息（0xB1/1），和官方支持页点"连接"时发的是同一条。
pub async fn device_info() -> Result<(), Box<dyn Error>> {
    let (_name, p) = connect_easyplay().await?;
    let replies = priv_request(&p, 1, 0xB1, 1, &[]).await?;
    // 回包可能被拆成多段通知，拼起来再按帧切
    let all: Vec<u8> = replies.concat();
    let mut i = 0;
    while i + 15 <= all.len() {
        if all[i] != 0x55 {
            i += 1;
            continue;
        }
        let len = u32::from_le_bytes(all[i + 4..i + 8].try_into().unwrap()) as usize;
        if len < 14 || i + len + 1 > all.len() {
            break;
        }
        let f = &all[i..=i + len];
        let ok = crc8(&f[0..8]) == f[8] && crc8(&f[0..len]) == f[len];
        println!(
            "\n帧: cmdType 0x{:02X} cmd {} packType {}  CRC {}",
            f[10], f[11], f[12], if ok { "对" } else { "错" }
        );
        let pl = &f[14..len];
        if f[10] == 0xB1 && f[12] == 0 && !pl.is_empty() {
            let fw_len = if pl.len() >= 82 { 16 } else { 8 };
            let u = 41 + fw_len;
            println!("  结果码  {}", pl[0]);
            if pl.len() > u {
                println!("  型号    {}", cstr(&pl[1..17]));
                println!("  序列号  （不显示）");
                println!("  固件    {}", cstr(&pl[41..41 + fw_len]));
                println!("  电量    {}%", pl[u]);
                if pl.len() >= u + 9 {
                    println!("  硬件    {}", cstr(&pl[u + 1..u + 9]));
                }
                if pl.len() >= u + 25 {
                    println!("  SKU     {}", cstr(&pl[u + 9..u + 25]));
                }
            }
        }
        i += len + 1;
    }
    p.disconnect().await?;
    Ok(())
}

/// 把收到的字节按帧切开，逐帧打印 cmdType/cmd/packType/payload。
fn print_frames(all: &[u8]) {
    let mut i = 0;
    while i + 15 <= all.len() {
        if all[i] != 0x55 {
            i += 1;
            continue;
        }
        let len = u32::from_le_bytes(all[i + 4..i + 8].try_into().unwrap()) as usize;
        if len < 14 || i + len + 1 > all.len() {
            break;
        }
        let f = &all[i..=i + len];
        let ok = crc8(&f[0..8]) == f[8] && crc8(&f[0..len]) == f[len];
        println!(
            "  帧: 方向 0x{:02X} cmdType 0x{:02X} cmd {} packType {} CRC {} payload [{}]",
            f[9], f[10], f[11], f[12], if ok { "对" } else { "错" },
            f[14..len].iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
        );
        i += len + 1;
    }
}

/// 试探：用几种写法发"灯开关=关"，遇到结果码 0 就立刻发对应的"开"并停止。
pub async fn light_toggle_probe() -> Result<(), Box<dyn Error>> {
    let (_name, p) = connect_easyplay().await?;
    let variants: &[(&[u8], &[u8])] = &[
        (&[0x01, 0x0F, 0x00], &[0x01, 0x0F, 0x64]),
        (&[0x0F, 0x00], &[0x0F, 0x64]),
        (&[0x00, 0x0F, 0x00], &[0x00, 0x0F, 0x64]),
        (&[0x02, 0x0F, 0x00], &[0x02, 0x0F, 0x64]),
    ];
    let mut seq = 1u8;
    for (off, on) in variants {
        println!("\n== 关灯写法 {:02X?}", off);
        let r = priv_request(&p, seq, 0xB4, 6, off).await?;
        seq += 1;
        let all = r.concat();
        print_frames(&all);
        let ok = all.len() > 15 && all[10] == 0xB4 && all[12] == 0 && all[14] == 0;
        if ok {
            println!("  ★ 被接受。4 秒后用同样写法开灯");
            tokio::time::sleep(Duration::from_secs(4)).await;
            let r = priv_request(&p, seq, 0xB4, 6, on).await?;
            print_frames(&r.concat());
            break;
        }
        tokio::time::sleep(Duration::from_millis(800)).await;
    }
    p.disconnect().await?;
    Ok(())
}

/// 试探：只带设置项 0x0F、不带值，看是不是"读取"。
pub async fn light_read_probe() -> Result<(), Box<dyn Error>> {
    let (_name, p) = connect_easyplay().await?;
    for (seq, pl) in [(1u8, [0x01u8, 0x0F]), (2, [0x02, 0x0F])] {
        println!("\n== 0xB4/6 payload {:02X?}", pl);
        let r = priv_request(&p, seq, 0xB4, 6, &pl).await?;
        print_frames(&r.concat());
        tokio::time::sleep(Duration::from_millis(800)).await;
    }
    p.disconnect().await?;
    Ok(())
}
