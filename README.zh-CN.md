# jazz-comp-trainer：爵士伴奏练习软件

[English](README.md) | 中文

## 下载（Windows）

从 [Releases](https://github.com/XiaoxiaoZ/jazz-comp-trainer/releases/latest) 下载下面任意一个：

- **安装包**：`jazz-comp-trainer-v0.1.0-windows-x64-setup.exe`。只给当前用户安装，不需要管理员权限，装在 `%LOCALAPPDATA%\Programs\jazz-comp-trainer`，带开始菜单快捷方式。在 Windows 设置 → 应用里卸载，卸载时会保留你的谱和自定义 voicing。
- **zip 版**：`jazz-comp-trainer-v0.1.0-windows-x64.zip`。解压到一个有写入权限的地方（比如"文档"），双击 `jazz-comp-trainer.exe`。

两种都带了音色库和示例谱。程序没有代码签名，第一次打开时 Windows SmartScreen 可能会拦：点"更多信息"→"仍要运行"。谱、自定义 voicing 和设置都存在程序所在的文件夹里。

（项目最初叫 jazz-practice，是"和弦进行 + 分层亮灯"练习器，后转为伴奏练习软件，见下。）

## 方向（2026-12-13 定）：伴奏练习软件
不再依赖实体灯。做一个同类于 iReal Pro 的原创练习软件（界面、名字、曲库都是自己的）：
- 和弦谱编辑与播放（速度、swing、预备拍、循环），节拍器可只响 **2、4 拍**
- 程序生成的爵士鼓（swing ride、2/4 踩镲、comping）和 walking bass（也可 2-feel）
- 每个和弦给出 voicing 选项由用户挑：原位/各转位、rootless A/B、shell、drop 2
- 每个和弦给出音阶候选由用户挑，可**自定义音阶**
- 显示当前/下一个和弦、和弦音/张力音/避免音；可接 MIDI 键盘看自己弹的音
- 技术：Rust + egui 桌面程序；声音用内置 SoundFont 合成（rustysynth），以后鼓可换成真人 loop

### 已完成：core 第一部分
- `src/theory.rs`：音名、和弦符号解析（maj7/m7/7/m7b5/dim7/sus/alt/#11/b9/斜线低音…）、23 个内置音阶、
  按和弦给音阶候选（第一个是默认）、自定义音阶（以 C 为根写音名，可存成文本再读回）、
  音的角色（和弦音 / 张力音 / 避免音 = 高于和弦音半音，属七的 b9 除外 / 音阶外）
- `src/chart.rs`：和弦谱格式（见文件头），`%` 重复，一小节可写多个和弦平分
- `src/voicing.rs`：voicing 选项（rootless A/B、shell 1-3-7 / 1-7-3、drop 2、原位、各转位），9/13 度按所选音阶取（如 altered 上自动用 b9、b13）
- `src/bass.rs`：walking bass / 2-feel。每个和弦第一拍弹根音（斜线和弦弹低音），最后一拍用接近音（半音、五度、音阶级进）引向下一个根音，中间拍走和弦音/音阶音；音域 E1–G3，不出现大跳；同一 seed 结果固定
- `src/arrange.rs`：编排——swing ride + 2/4 踩镲 + 底鼓轻踩 + 随机军鼓 comping；钢琴按默认 voicing 弹 Charleston 等节奏型；
  节拍器默认只响 2、4 拍；1 小节预备拍
- `src/audio.rs`：rustysynth 合成 + cpal 实时输出（事件在音频回调里按采样点触发）；也能离线渲染 WAV
- 音色库：GeneralUser GS v2.0.3（S. Christian Collins，免费可自由使用），**不进仓库**。自己编译时从[作者网站](https://www.schristiancollins.com/generaluser.php)或[它的 GitHub 仓库](https://github.com/mrbumpy409/GeneralUser-GS)下载 `GeneralUser-GS.sf2`，放在 `assets/GeneralUser-GS.sf2`（Release 的 zip 里已经带了）
- 播放：`jazz-comp-trainer play charts/ii-V-I.txt [--click 24|all|off] [--2feel] [--no-drums] [--no-bass] [--no-comp] [--choruses N] [--tempo N] [--seed N] [--wav 输出.wav]`
- 试听样例在 `renders/`
- 查看：`jazz-comp-trainer chart charts/ii-V-I.txt`（每个和弦的音阶、角色、所有 voicing，以及 walking / 2-feel bass）
- 示例谱在 `charts/` 里：四首曲子（`autumn-leaves`、`blue-bossa`、`fly-me-to-the-moon`、`mack-the-knife`），每个和弦都选好了音阶和 voicing；12 个调的 ii-V-I 练习（`ii-V-I-rootless-12-keys`、`minor-ii-V-i-12-keys`）；还有几段短的和弦进行。在"文件"框里输入路径，比如 `charts/autumn-leaves.txt`，再点"打开"。

## 目标（最初设想）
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
- 灯光测试（`cargo run -- lights [起始通道]`）：**USB MIDI 的 Note On 控制不了键灯**
  - ch1、ch16：力度 1/40/80/127、四音和弦，都不亮
  - ch1–9、ch11–16 逐个发 C5，都不亮
  - ch16 上 MIDI 36–96 逐音扫描，都不亮
- 琴收到 USB 发来的 Note On 会**发声**但**不亮灯**；本地按键时灯会亮。说明灯只跟随本地按键，外部音符只走发声
- ⚠️ **往 ch10 发 Note On 会让琴卡死并从 USB 掉线**（复现 2 次），按键也失灵，需要关机重启。不要往 ch10 发消息
- 推测灯光只能通过官方 App 的私有协议控制（可能走蓝牙），留待以后逆向；先用屏幕模拟器做 Display

## 路线
1. 用 midir 列出 Windows 上所有 MIDI 输入/输出端口，确认硬件被识别
2. 打印按键的 note on/off
3. 写 core 和屏幕模拟器

## 实体灯：WS2812 灯带 + M5Stack Core（选定方案）
EasyPlay 的键灯无法由外部控制（见上），改为在雅马哈电钢琴后沿贴一条 WS2812B 灯带，由 M5Stack Core 驱动。

**采购清单**：WS2812B 144 灯/米 5V 灯带 2 m（88 键约需 1.22 m / 176 颗）；5V 4A 电源；330 Ω 电阻（串在数据线）；
1000 µF/10 V 电容（并在灯带电源）；杜邦线或 Grove 线；可选带乳白扩散罩的铝槽。

**接线**：灯带 DIN ← 330 Ω ← M5 Port C 的 GPIO17（先拔掉原来的 RGB 单元）；灯带 5V/GND 接外部电源；
**电源 GND 和 M5 的 GND 要连在一起**；不要用 M5 给灯带供电。

**软件**：
- `device/piano_leds.py`：M5 上的 MicroPython 程序，串口一行一条命令（C/R/B/S/?/Q，见文件头），带总电流上限。
  用 M5code 仓库的工具装到 `/flash/piano_leds.py`；不改桌宠的 `main.py`，M5 重启即回到桌宠。
- `src/strip.rs`：键位几何（后沿处 C–E 五等分、F–B 七等分）→ 灯号，两点校准（最低/最高键对准的灯号），串口驱动。
- `jazz-comp-trainer strip-test`：逐键走一遍 A0→C8，再显示一个分层示例。

## 图形界面

直接运行（不带参数）就是图形界面，`jazz-comp-trainer gui 谱文件` 可直接打开某个谱；原来的端口列表改成 `ports` 子命令。

![界面截图](docs/gui.png)

- 上方：播放/停止、速度、swing、节拍器（2、4 拍 / 每拍 / 关）、Bass（walking / 2-feel / 关）、鼓、钢琴、循环；最右边的按钮切换中文 / English，选择存在 `settings.txt`。
- 左边：和弦谱文本，可打开、保存、应用改动。格式 `和弦 : 音阶 : 拍数 : voicing`，后三项可省；
  voicing 关键字：root、inv1、inv2、inv3、rootlessA、rootlessB、shell137、shell173、drop2。
- 中间：当前和弦（播放时提前半拍切换）、下一个和弦；当前音阶的每个音和级数（1 9 b3 11 5 13 b7 这种写法，按角色上色）；
  谱面每格写和弦名和音阶名（点选和弦）；键盘上每个音阶内的键标出级数，键盘配色
  （橙=和弦音、蓝=张力音、红=避免音、黑点=伴奏 voicing、绿框=你按的键）。
- 右边：给选中的和弦挑音阶和 voicing（每个 voicing 都列出具体音），自定义 voicing（存在 `voicings.txt`），以及自定义音阶（存在 `scales.txt`）。

### 自定义 voicing

从低到高写级数，比如 `3 7 9 13`、`b7 9 3 13`、`1 4 b7 b3 5`（So What 型）。
1 3 5 7 9 11 13 会按当前和弦和所选音阶取实际的音（G7 选 altered 时 9 是 b9、13 是 b13）；
也可以写死 b9 #9 #11 b13 b3 b5 #5 6 b7 2 4。存好后每个和弦都能选，谱里写名字即可：
`G7 : altered : 4 : guide-3-7-9-13`。
- 下方：选 MIDI 输入设备并连接（USB 端口，或选“蓝牙（自动找琴）”直接连蓝牙 MIDI 键盘，比如 EasyPlay，不用先在 Windows 里配对），你弹的音会标在键盘上并说明是哪类音。勾上“电脑弹出我按的键”，你按的键（含延音踏板）会用软件的钢琴音色从电脑发声，适合没有喇叭的 MIDI 键盘；选择会记住。

### 多选音阶和 voicing

每个和弦可以选好几个音阶和 voicing（谱里用逗号分开，比如
`Dm7 : dorian, aeolian, minor pentatonic : 4 : rootlessA, guide-3-7-9-13`）：

- 中间把选中的音阶一排一排同时列出来（音名 + 级数），点哪一排，键盘就按那个音阶标颜色和级数；
  voicing 也同时列出，点哪个，键盘上的黑点就显示哪个。
- 伴奏和 bass 用 ① 那个；右边每个选项旁的“设为伴奏用”可以把它挪到第一。
- 在界面上选音阶、voicing，改速度、swing，都会自动存回谱文件（谱文件读不进来时不会自动存，免得覆盖）。

改动在下次按播放时生效。

## 许可证

[MIT](LICENSE)。音色库 GeneralUser GS 不在本仓库里；Release 的 zip 里带了一份，适用它自己的许可（`assets/GeneralUser-GS-LICENSE.txt`）。
