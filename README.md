# 爵士即兴练习器（和弦进行 + 分层亮灯）

## 目标
- 按写好的和弦进行播放，带 swing 节拍
- 屏幕显示当前和弦（以及下一个和弦）
- 键盘灯分层显示当前和弦可用的音：
  - 和弦音（1 3 5 7）：亮色
  - 张力音（由指定的音阶决定）：暗色
  - 避免音：不亮或警示色
  - 可选：V→I 解决时标出 guide tone（3、7 级的半音解决）
- 换和弦前提前约半拍切换灯

## 已定的决定
- 每个和弦用什么音阶由用户指定，程序不从调去推导
  （V7 上常用 altered、半全音阶、Phrygian dominant 等）
- 走钢琴键盘路线
- 语言：Rust（midir 负责 MIDI）

## 输入格式（草案）
```
key: C   tempo: 140   swing: 0.6
Dm7 : dorian : 4 | G7 : altered : 4 | Cmaj7 : lydian : 8
```

## 架构
- core：解析进行 → 时间轴上的 (Chord, Scale, ToneRole per pitch)
- trait Display：屏幕模拟器（先做）/ 实体灯（后接）
- MIDI 输入：读实际按的键，用来反馈

## 当前进度：第一步（MIDI 连通）
```
cargo run                          # 列出所有 MIDI 输入/输出端口
cargo run -- monitor [端口号]      # 打印 note on/off，回车退出
cargo run -- monitor [端口号] 20   # 监听 20 秒后退出
```

## 硬件笔记：Cubyfun EasyPlay 2 Pro（USB-C）
- Windows 免驱，端口名 `EASYPLAY2 MIDI`（输入 + 输出），USB VID_0C45 PID_7320
- 按键发标准 Note On/Off，**通道 16**，**力度固定 127**；已见到的音域 E4–C6
- 灯光测试（`cargo run -- lights [起始通道]`）：ch1、ch16 上的 Note On（力度 1/40/80/127、和弦）**都不亮灯**；ch2–9 也没看到灯亮
- ⚠️ **往 ch10 发 Note On 会让琴卡死并从 USB 掉线**（复现 2 次），按键也失灵，需要关机重启。不要往 ch10 发消息
- ch11–16 和逐音扫描还没测

## 路线
1. 用 midir 列出 Windows 上所有 MIDI 输入/输出端口，确认硬件被识别
2. 打印按键的 note on/off
3. 写 core 和屏幕模拟器
