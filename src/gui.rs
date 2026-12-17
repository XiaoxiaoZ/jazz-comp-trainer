//! 图形界面（eframe / egui）。
//!
//! 布局：上方播放控制；左边和弦谱文本；中间当前/下一个和弦、和弦格子、键盘配色；
//! 右边给选中的和弦挑音阶和 voicing，以及自定义音阶；下方 MIDI 输入。

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use rustysynth::SoundFont;

use crate::arrange::{self, Click, Options};
use crate::audio::{self, Playback};
use crate::bass::Feel;
use crate::chart::{parse_chart, Chart};
use crate::theory::{degree, note_name, role, scale_spelling, Role, ScaleBook};
use crate::voicing;

const DEFAULT_CHART: &str = "title: ii-V-I in C\nkey: C   tempo: 140   swing: 0.6\nDm7 : dorian : 4 | G7 : altered : 4 | Cmaj7 : lydian : 8 |\n";
const CUSTOM_SCALES_FILE: &str = "scales.txt";
const CUSTOM_VOICINGS_FILE: &str = "voicings.txt";

const C_CHORD: Color32 = Color32::from_rgb(255, 176, 40);
const C_TENSION: Color32 = Color32::from_rgb(110, 160, 235);
const C_AVOID: Color32 = Color32::from_rgb(215, 65, 65);
const C_HELD: Color32 = Color32::from_rgb(40, 200, 90);

struct Playing {
    pb: Playback,
    intro: f64,
    end: f64,
}

pub struct App {
    book: ScaleBook,
    chart: Chart,
    text: String,
    path: String,
    error: Option<String>,
    status: String,
    opt: Options,
    looping: bool,
    sf: Result<Arc<SoundFont>, String>,
    playing: Option<Playing>,
    selected: usize,
    custom_name: String,
    custom_steps: [bool; 12],
    voicing_name: String,
    /// 键盘上显示第几个选中的音阶 / voicing（自己挑）。
    kb_scale: usize,
    /// 谱文件成功读进来之后才自动保存，免得用默认谱覆盖读不进来的文件。
    autosave: bool,
    kb_voicing: usize,
    voicing_degrees: String,
    midi_ports: Vec<String>,
    midi_sel: usize,
    midi_conn: Option<midir::MidiInputConnection<()>>,
    /// 蓝牙 MIDI 输入（选择列表最后一项）。
    ble: Option<crate::ble_midi::BleInput>,
    held: Arc<Mutex<BTreeSet<u8>>>,
    /// 电脑弹出我按的键：MIDI 回调往队列里放消息，`live` 的音频流取出来发声。
    live_queue: audio::LiveQueue,
    live: Option<audio::Live>,
}

fn setup_fonts(ctx: &egui::Context) {
    // egui 自带字体没有中文，借用系统的微软雅黑/黑体
    let mut fonts = egui::FontDefinitions::default();
    for (name, path) in [("msyh", "C:/Windows/Fonts/msyh.ttc"), ("simhei", "C:/Windows/Fonts/simhei.ttf")] {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fd = egui::FontData::from_owned(bytes);
            fd.index = 0;
            fonts.font_data.insert(name.to_owned(), Arc::new(fd));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push(name.to_owned());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<String>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let mut book = ScaleBook::default();
        let mut status = String::new();
        if let Ok(t) = std::fs::read_to_string(CUSTOM_SCALES_FILE) {
            match book.load_custom(&t) {
                Ok(n) => status = trf!("读入 {n} 个自定义音阶", "Loaded {n} custom scales"),
                Err(e) => status = trf!("{CUSTOM_SCALES_FILE} 有误：{e}", "Error in {CUSTOM_SCALES_FILE}: {e}"),
            }
        }
        if let Ok(t) = std::fs::read_to_string(CUSTOM_VOICINGS_FILE) {
            match book.load_voicings(&t) {
                Ok(n) => status += &trf!("  读入 {n} 个自定义 voicing", "  Loaded {n} custom voicings"),
                Err(e) => status += &trf!("  {CUSTOM_VOICINGS_FILE} 有误：{e}", "  Error in {CUSTOM_VOICINGS_FILE}: {e}"),
            }
        }
        let path = path.unwrap_or_else(|| "charts/ii-V-I.txt".to_string());
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_CHART.to_string());
        let (chart, load_err) = match parse_chart(&text, &book) {
            Ok(c) => (c, None),
            Err(e) => (parse_chart(DEFAULT_CHART, &book).unwrap(), Some(trf!("{path} 读不进来：{e}（先显示默认谱，改好后点“应用改动”）", "Cannot read {path}: {e} (showing the default chart; fix it and click \"Apply\")"))),
        };
        let sf = arrange::find_soundfont().and_then(|p| audio::load_soundfont(&p).map_err(|e| e.to_string()));
        let midi_ports = list_midi_inputs();
        App {
            book,
            chart,
            text,
            path,
            error: load_err.clone(),
            status,
            opt: Options { choruses: 4, ..Default::default() },
            looping: true,
            sf,
            playing: None,
            selected: 0,
            custom_name: String::new(),
            custom_steps: [true, false, true, false, true, false, false, true, false, true, false, false],
            voicing_name: String::new(),
            kb_scale: 0,
            autosave: load_err.is_none(),
            kb_voicing: 0,
            voicing_degrees: "3 7 9 13".into(),
            midi_ports,
            midi_sel: 0,
            midi_conn: None,
            ble: None,
            held: Arc::default(),
            live_queue: Arc::default(),
            live: None,
        }
        .with_monitor()
    }

    /// 按设置打开或关掉监听发声。打不开（没音色库、没声卡）就关掉开关并显示原因。
    fn with_monitor(mut self) -> Self {
        self.sync_monitor();
        self
    }

    fn sync_monitor(&mut self) {
        if !crate::i18n::monitor() {
            self.live = None;
            return;
        }
        if self.live.is_some() {
            return;
        }
        let res = match &self.sf {
            Ok(sf) => audio::live(sf, self.live_queue.clone()).map_err(|e| e.to_string()),
            Err(e) => Err(e.clone()),
        };
        match res {
            Ok(l) => self.live = Some(l),
            Err(e) => {
                crate::i18n::set_monitor(false);
                self.status = trf!("电脑发声打不开：{e}", "Cannot play your keys: {e}");
            }
        }
    }

    fn apply_text(&mut self) {
        match parse_chart(&self.text, &self.book) {
            Ok(c) => {
                self.chart = c;
                self.error = None;
                self.autosave = true;
                self.selected = self.selected.min(self.chart.entries.len() - 1);
                self.status = tr!("和弦谱已更新", "Chart updated").into();
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// 界面上改了音阶/voicing/速度后，把谱写回文本框。
    fn sync_text(&mut self) {
        self.text = self.chart.to_text(&self.book);
        self.error = None;
        if self.autosave && !self.path.trim().is_empty() {
            match std::fs::write(&self.path, &self.text) {
                Ok(()) => self.status = trf!("已自动保存到 {}", "Autosaved to {}", self.path),
                Err(e) => self.status = trf!("自动保存失败：{e}", "Autosave failed: {e}"),
            }
        }
    }

    fn play(&mut self) {
        let sf = match &self.sf {
            Ok(sf) => sf.clone(),
            Err(e) => {
                self.status = trf!("不能播放：{e}", "Cannot play: {e}");
                return;
            }
        };
        let mut opt = self.opt.clone();
        if self.looping {
            opt.choruses = 200;
        }
        opt.seed = opt.seed.wrapping_add(1);
        self.opt.seed = opt.seed;
        let (notes, end) = arrange::arrange(&self.chart, &self.book, &opt);
        match audio::play(&sf, &notes, end, self.chart.tempo, self.chart.swing) {
            Ok(pb) => {
                let intro = (opt.count_in_bars * self.chart.beats_per_bar) as f64;
                self.playing = Some(Playing { pb, intro, end });
                self.status = tr!("播放中（改动在下次播放时生效）", "Playing (changes take effect next time you press play)").into();
            }
            Err(e) => self.status = trf!("播放失败：{e}", "Playback failed: {e}"),
        }
    }

    /// (正在播的和弦, 显示用的和弦（提前半拍）, 当前拍信息)
    fn position(&self) -> (Option<usize>, usize, String) {
        if let Some(p) = &self.playing {
            let b = p.pb.beat();
            if b < p.intro {
                let left = (p.intro - b).ceil() as u32;
                return (None, 0, trf!("预备拍 {left}", "Count-in {left}"));
            }
            let pos = (b - p.intro).min(p.end - p.intro - 1e-6);
            let total = self.chart.total_beats();
            let cur = self.chart.index_at(pos);
            let show = self.chart.index_at(pos + 0.5).unwrap_or(0);
            let chorus = (pos / total).floor() as u32 + 1;
            let in_song = pos.rem_euclid(total);
            let bpb = self.chart.beats_per_bar as f64;
            let info = trf!(
                "第 {chorus} 遍  第 {} 小节  第 {} 拍",
                "Chorus {chorus}  bar {}  beat {}",
                (in_song / bpb).floor() as u32 + 1,
                (in_song % bpb).floor() as u32 + 1
            );
            (cur, show, info)
        } else {
            (None, self.selected, String::new())
        }
    }

    /// MIDI 消息的统一处理（USB 和蓝牙共用）：记下按住的键，需要时送去发声。
    fn midi_handler(&self, ctx: &egui::Context) -> impl Fn(&[u8]) + Send + 'static {
        let held = self.held.clone();
        let queue = self.live_queue.clone();
        let ctx = ctx.clone();
        move |msg: &[u8]| {
            if crate::i18n::monitor() {
                if let Some(m) = audio::live_message(msg) {
                    queue.lock().unwrap().push(m);
                }
            }
            if msg.len() >= 3 {
                let (kind, key, vel) = (msg[0] & 0xF0, msg[1], msg[2]);
                let mut h = held.lock().unwrap();
                match kind {
                    0x90 if vel > 0 => {
                        h.insert(key);
                    }
                    0x80 | 0x90 => {
                        h.remove(&key);
                    }
                    _ => {}
                }
                ctx.request_repaint();
            }
        }
    }

    fn disconnect_midi(&mut self) {
        self.midi_conn = None;
        self.ble = None;
        self.held.lock().unwrap().clear();
        self.live_queue.lock().unwrap().push([0xB0, 123, 0]); // 全部音符关
    }

    fn connect_midi(&mut self, ctx: &egui::Context) {
        self.disconnect_midi();
        let handler = self.midi_handler(ctx);
        if self.midi_sel == self.midi_ports.len() {
            let ctx2 = ctx.clone();
            self.ble = Some(crate::ble_midi::start(handler, move || ctx2.request_repaint()));
            self.status = tr!("蓝牙：正在找琴……", "Bluetooth: searching…").into();
            return;
        }
        let Ok(input) = midir::MidiInput::new("jazz-comp-trainer-gui") else { return };
        let ports = input.ports();
        let Some(port) = ports.get(self.midi_sel) else { return };
        match input.connect(port, "jazz-comp-trainer-in", move |_, msg, _| handler(msg), ()) {
            Ok(c) => {
                self.midi_conn = Some(c);
                self.status = trf!("已连接 MIDI 输入：{}", "Connected MIDI input: {}", self.midi_ports[self.midi_sel]);
            }
            Err(e) => self.status = trf!("连接 MIDI 失败：{e}", "MIDI connection failed: {e}"),
        }
    }

    /// 每帧看一眼蓝牙状态：连上、失败或断开时更新状态栏。
    fn poll_ble(&mut self) {
        let Some(ble) = &self.ble else { return };
        let st = ble.state.lock().unwrap().clone();
        use crate::ble_midi::BleState::*;
        match st {
            Scanning => {}
            Connected(name) => self.status = trf!("已用蓝牙连接：{name}", "Connected over Bluetooth: {name}"),
            Failed(e) => {
                self.status = trf!("蓝牙：{e}", "Bluetooth: {e}");
                self.ble = None;
                self.held.lock().unwrap().clear();
            }
            Closed => {
                self.ble = None;
                self.held.lock().unwrap().clear();
            }
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.playing.is_some() {
                if ui.button(RichText::new(tr!("■ 停止", "■ Stop")).size(18.0)).clicked() {
                    self.playing = None;
                    self.status = tr!("已停止", "Stopped").into();
                }
            } else if ui.button(RichText::new(tr!("▶ 播放", "▶ Play")).size(18.0)).clicked() {
                self.play();
            }
            ui.separator();
            ui.label(tr!("速度", "Tempo"));
            if ui.add(egui::DragValue::new(&mut self.chart.tempo).range(40.0..=360.0).speed(1.0)).changed() {
                self.sync_text();
            }
            ui.label("Swing");
            if ui.add(egui::Slider::new(&mut self.chart.swing, 0.5..=0.75).step_by(0.01)).changed() {
                self.sync_text();
            }
            ui.separator();
            ui.label(tr!("节拍器", "Click"));
            egui::ComboBox::from_id_salt("click")
                .selected_text(match self.opt.click {
                    Click::TwoFour => tr!("2、4 拍", "2 & 4"),
                    Click::All => tr!("每拍", "Every beat"),
                    Click::Off => tr!("关", "Off"),
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.opt.click, Click::TwoFour, tr!("2、4 拍", "2 & 4"));
                    ui.selectable_value(&mut self.opt.click, Click::All, tr!("每拍", "Every beat"));
                    ui.selectable_value(&mut self.opt.click, Click::Off, tr!("关", "Off"));
                });
            ui.label("Bass");
            egui::ComboBox::from_id_salt("bass")
                .selected_text(match self.opt.bass {
                    Some(Feel::Walking) => "Walking",
                    Some(Feel::TwoFeel) => "2-feel",
                    None => tr!("关", "Off"),
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.opt.bass, Some(Feel::Walking), "Walking");
                    ui.selectable_value(&mut self.opt.bass, Some(Feel::TwoFeel), "2-feel");
                    ui.selectable_value(&mut self.opt.bass, None, tr!("关", "Off"));
                });
            ui.checkbox(&mut self.opt.drums, tr!("鼓", "Drums"));
            ui.checkbox(&mut self.opt.comp, tr!("钢琴", "Piano"));
            ui.separator();
            ui.checkbox(&mut self.looping, tr!("循环", "Loop"));
            if !self.looping {
                ui.add(egui::DragValue::new(&mut self.opt.choruses).range(1..=50).suffix(tr!(" 遍", " choruses")));
            }
            ui.separator();
            // 语言切换：按钮上写的是要切到的语言
            if ui.button(tr!("English", "中文")).clicked() {
                crate::i18n::set_en(!crate::i18n::is_en());
                if let Err(e) = crate::i18n::save() {
                    self.status = trf!("语言设置保存失败：{e}", "Could not save the language setting: {e}");
                }
            }
        });
    }

    fn left_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr!("和弦谱", "Chart"));
        ui.horizontal(|ui| {
            ui.label(tr!("文件", "File"));
            ui.text_edit_singleline(&mut self.path);
        });
        ui.horizontal(|ui| {
            if ui.button(tr!("打开", "Open")).clicked() {
                match std::fs::read_to_string(&self.path) {
                    Ok(t) => {
                        self.text = t;
                        self.autosave = false;
                        self.apply_text();
                    }
                    Err(e) => self.status = trf!("打不开 {}：{e}", "Cannot open {}: {e}", self.path),
                }
            }
            if ui.button(tr!("保存", "Save")).clicked() {
                self.apply_text();
                if self.error.is_none() {
                    match std::fs::write(&self.path, self.chart.to_text(&self.book)) {
                        Ok(()) => self.status = trf!("已保存到 {}", "Saved to {}", self.path),
                        Err(e) => self.status = trf!("保存失败：{e}", "Save failed: {e}"),
                    }
                }
            }
            if ui.button(tr!("应用改动", "Apply")).clicked() {
                self.apply_text();
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(C_AVOID, e);
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut self.text)
                    .code_editor()
                    .desired_rows(18)
                    .desired_width(f32::INFINITY),
            );
            ui.label(
                RichText::new(
                    tr!("格式：和弦 : 音阶 : 拍数 : voicing（后三项可省）\n一小节写多个和弦用空格分开；% 重复上一小节\n例：Dm7 G7 | Cmaj7 : lydian : 8 | A7alt : altered : 4 : rootlessB", "Format: chord : scales : beats : voicings (last three optional)\nSeveral chords in a bar are separated by spaces; % repeats the previous bar\nExample: Dm7 G7 | Cmaj7 : lydian : 8 | A7alt : altered : 4 : rootlessB"),
                )
                .small()
                .weak(),
            );
        });
    }

    fn right_panel(&mut self, ui: &mut egui::Ui) {
        let i = self.selected;
        let e = self.chart.entries[i].clone();
        ui.heading(trf!("选中：{}", "Selected: {}", e.chord.symbol));
        let bpb = self.chart.beats_per_bar as f64;
        ui.label(trf!(
            "第 {} 小节第 {} 拍起，{} 拍",
            "From bar {} beat {}, {} beats",
            (e.start / bpb).floor() as u32 + 1,
            (e.start % bpb).floor() as u32 + 1,
            e.beats
        ));
        ui.add_space(6.0);

        ui.label(RichText::new(tr!("音阶（可多选；①是伴奏用的）", "Scales (multi-select; ① drives the accompaniment)")).strong());
        let cands: Vec<String> = self.book.candidates(&e.chord).iter().map(|s| s.name.clone()).collect();
        let mut list: Vec<String> = self.chart.scales_of(&self.book, i).iter().map(|s| s.to_string()).collect();
        let mut changed = false;
        for (k, name) in cands.iter().enumerate() {
            let pos = list.iter().position(|x| x == name);
            ui.horizontal(|ui| {
                let mark = pos.map(|p| format!("{} ", circled(p))).unwrap_or_default();
                let rec = if k == 0 { tr!("（推荐）", " (suggested)") } else { "" };
                if ui.selectable_label(pos.is_some(), format!("{mark}{name}{rec}")).clicked() {
                    match pos {
                        Some(p) if list.len() > 1 => {
                            list.remove(p);
                        }
                        Some(_) => {}
                        None => list.push(name.clone()),
                    }
                    changed = true;
                }
                if let Some(p) = pos {
                    if p > 0 && ui.small_button(tr!("设为伴奏用", "Use for comping")).clicked() {
                        let x = list.remove(p);
                        list.insert(0, x);
                        changed = true;
                    }
                }
            });
        }
        if changed {
            self.chart.entries[i].scales = list;
            self.sync_text();
        }
        ui.add_space(8.0);

        ui.label(RichText::new(tr!("Voicing（可多选；①是伴奏用的）", "Voicings (multi-select; ① drives the accompaniment)")).strong());
        let mut vlist = self.chart.voicings_of(i);
        let scale = self.chart.scale_name(&self.book, i, 0).and_then(|n| self.book.get(n)).cloned();
        let mut changed = false;
        for (k, kind) in voicing::options_in(&e.chord, &self.book).into_iter().enumerate() {
            let notes = scale
                .as_ref()
                .map(|s| notes_text(&voicing::realize(&self.book, &e.chord, s, kind, 52)))
                .unwrap_or_default();
            let pos = vlist.iter().position(|x| *x == kind);
            ui.horizontal(|ui| {
                let mark = pos.map(|p| format!("{} ", circled(p))).unwrap_or_default();
                let rec = if k == 0 { tr!("（推荐）", " (suggested)") } else { "" };
                if ui.selectable_label(pos.is_some(), format!("{mark}{}{rec}  [{notes}]", kind.label_in(&self.book))).clicked() {
                    match pos {
                        Some(p) if vlist.len() > 1 => {
                            vlist.remove(p);
                        }
                        Some(_) => {}
                        None => vlist.push(kind),
                    }
                    changed = true;
                }
                if let Some(p) = pos {
                    if p > 0 && ui.small_button(tr!("设为伴奏用", "Use for comping")).clicked() {
                        let x = vlist.remove(p);
                        vlist.insert(0, x);
                        changed = true;
                    }
                }
            });
        }
        if changed {
            self.chart.entries[i].voicings = vlist;
            self.sync_text();
        }
        ui.add_space(12.0);
        ui.separator();

        ui.label(RichText::new(tr!("自定义 voicing（从低到高写级数）", "Custom voicing (degrees from low to high)")).strong());
        ui.horizontal(|ui| {
            ui.label(tr!("名字", "Name"));
            ui.text_edit_singleline(&mut self.voicing_name);
        });
        ui.horizontal(|ui| {
            ui.label(tr!("级数", "Degrees"));
            ui.text_edit_singleline(&mut self.voicing_degrees);
        });
        ui.label(
            RichText::new(tr!("1 3 5 7 9 11 13 按和弦和所选音阶取实际的音（G7 altered 上 9 就是 b9）；也可写死 b9 #9 #11 b13 b3 b5 #5 6 b7。例：3 7 9 13、b7 9 3 13、1 4 b7 b3 5", "1 3 5 7 9 11 13 take their note from the chord and chosen scale (on G7 altered, 9 is b9); or fix them with b9 #9 #11 b13 b3 b5 #5 6 b7. Examples: 3 7 9 13, b7 9 3 13, 1 4 b7 b3 5"))
                .small()
                .weak(),
        );
        if ui.button(tr!("添加 / 更新 voicing", "Add / update voicing")).clicked() {
            match self.book.add_voicing(&self.voicing_name, &self.voicing_degrees) {
                Ok(()) => {
                    let _ = std::fs::write(CUSTOM_VOICINGS_FILE, self.book.voicings_text());
                    self.status = trf!("已保存自定义 voicing {}（{CUSTOM_VOICINGS_FILE}），所有和弦都能选", "Saved custom voicing {} ({CUSTOM_VOICINGS_FILE}); every chord can use it", self.voicing_name.trim());
                }
                Err(e) => self.status = trf!("不能添加：{e}", "Cannot add: {e}"),
            }
        }
        ui.add_space(8.0);
        ui.separator();

        ui.label(RichText::new(tr!("自定义音阶（以 C 为根）", "Custom scale (C as the root)")).strong());
        ui.horizontal(|ui| {
            ui.label(tr!("名字", "Name"));
            ui.text_edit_singleline(&mut self.custom_name);
        });
        ui.horizontal_wrapped(|ui| {
            for pc in 0..12u8 {
                let on = self.custom_steps[pc as usize];
                if ui.selectable_label(on, note_name(pc, true)).clicked() && pc != 0 {
                    self.custom_steps[pc as usize] = !on;
                }
            }
        });
        if ui.button(tr!("添加 / 更新", "Add / update")).clicked() {
            let notes: Vec<String> = (0..12).filter(|&p| self.custom_steps[p]).map(|p| p.to_string()).collect();
            match self.book.add_custom(&self.custom_name, &notes.join(" ")) {
                Ok(()) => {
                    let _ = std::fs::write(CUSTOM_SCALES_FILE, self.book.custom_text());
                    self.status = trf!("已保存自定义音阶 {}（{CUSTOM_SCALES_FILE}）", "Saved custom scale {} ({CUSTOM_SCALES_FILE})", self.custom_name.trim());
                }
                Err(e) => self.status = trf!("不能添加：{e}", "Cannot add: {e}"),
            }
        }
        for s in self.book.scales.iter().filter(|s| s.custom) {
            let notes: Vec<_> = s.steps.iter().map(|&x| note_name(x, true)).collect();
            ui.label(RichText::new(format!("{}：{}", s.name, notes.join(" "))).small());
        }
    }

    fn center(&mut self, ui: &mut egui::Ui) {
        let (cur, show, info) = self.position();
        let n = self.chart.entries.len();
        let e = &self.chart.entries[show];
        let next = &self.chart.entries[(show + 1) % n];
        let scale_names: Vec<String> = self.chart.scales_of(&self.book, show).iter().map(|s| s.to_string()).collect();
        let kinds = self.chart.voicings_of(show);
        let chord = e.chord.clone();
        let next_sym = next.chord.symbol.clone();
        let kb_s = self.kb_scale % scale_names.len().max(1);
        let kb_v = self.kb_voicing % kinds.len().max(1);

        ui.horizontal(|ui| {
            ui.label(RichText::new(&chord.symbol).size(54.0).strong());
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(scale_names.join(" / ")).size(20.0));
                ui.label(RichText::new(trf!("下一个：{next_sym}", "Next: {next_sym}")).size(20.0).weak());
            });
            ui.add_space(24.0);
            ui.label(RichText::new(info).size(18.0));
        });
        // 选中的每个音阶一排：音名 + 级数，按角色上色；点一排，键盘就显示它
        for (k, name) in scale_names.iter().enumerate() {
            let Some(sc) = self.book.get(name) else { continue };
            let spell = scale_spelling(&chord, sc);
            ui.horizontal(|ui| {
                let tag = if k == 0 { tr!("  伴奏", "  comping") } else { "" };
                let title = format!("{} {} {name}{tag}", circled(k), note_name(chord.root, true));
                if ui
                    .add_sized([300.0, 30.0], egui::Button::selectable(k == kb_s, RichText::new(title).size(18.0)))
                    .clicked()
                {
                    self.kb_scale = k;
                }
                ui.add_space(8.0);
                let box_w = 50.0;
                let h = 50.0;
                let (resp, painter) = ui.allocate_painter(Vec2::new(box_w * spell.len() as f32, h), Sense::click());
                if resp.clicked() {
                    self.kb_scale = k;
                }
                for (j, (pc, deg, rl)) in spell.iter().enumerate() {
                    let r = Rect::from_min_size(resp.rect.min + Vec2::new(j as f32 * box_w, 0.0), Vec2::new(box_w - 4.0, h));
                    let (fill, fg) = match rl {
                        Role::ChordTone => (C_CHORD, Color32::BLACK),
                        Role::Tension => (C_TENSION, Color32::BLACK),
                        Role::Avoid => (C_AVOID, Color32::WHITE),
                        Role::Outside => (Color32::from_gray(200), Color32::BLACK),
                    };
                    let fill = if k == kb_s { fill } else { fill.gamma_multiply(0.45) };
                    painter.rect_filled(r, 6.0, fill);
                    painter.text(Pos2::new(r.center().x, r.top() + 16.0), Align2::CENTER_CENTER, note_name(*pc, true), FontId::proportional(19.0), fg);
                    painter.text(Pos2::new(r.center().x, r.bottom() - 12.0), Align2::CENTER_CENTER, *deg, FontId::proportional(15.0), fg);
                }
            });
        }
        // 选中的 voicing：点哪个，键盘黑点就显示哪个
        if let Some(sc) = scale_names.first().and_then(|n| self.book.get(n)).cloned() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr!("Voicing：", "Voicing:")).size(16.0));
                for (k, kind) in kinds.iter().enumerate() {
                    let tag = if k == 0 { tr!(" 伴奏", " comping") } else { "" };
                    let notes = notes_text(&voicing::realize(&self.book, &chord, &sc, *kind, 52));
                    let t = format!("{} {}{tag} [{notes}]", circled(k), kind.label_in(&self.book));
                    if ui.selectable_label(k == kb_v, RichText::new(t).size(16.0)).clicked() {
                        self.kb_voicing = k;
                    }
                }
            });
        }
        ui.add_space(6.0);

        // 和弦谱：像纸面谱一样，每行 4 小节的方框
        let bpb = self.chart.beats_per_bar as f64;
        let bars = (self.chart.total_beats() / bpb).ceil() as usize;
        let mut clicked = None;
        let width = ui.available_width().min(1100.0);
        let cell_w = width / 4.0;
        let cell_h = 78.0;
        let rows = bars.div_ceil(4);
        let (resp, painter) = ui.allocate_painter(Vec2::new(width, rows as f32 * cell_h), Sense::click());
        let origin = resp.rect.min;
        let ink = ui.visuals().text_color();
        let paper = if ui.visuals().dark_mode { Color32::from_gray(30) } else { Color32::from_rgb(253, 251, 245) };
        painter.rect_filled(resp.rect, 4.0, paper);
        let click_pos = if resp.clicked() { resp.interact_pointer_pos() } else { None };
        for bar in 0..bars {
            let (row, col) = (bar / 4, bar % 4);
            let r = Rect::from_min_size(
                Pos2::new(origin.x + col as f32 * cell_w, origin.y + row as f32 * cell_h),
                Vec2::new(cell_w, cell_h),
            );
            let (b0, b1) = (bar as f64 * bpb, (bar + 1) as f64 * bpb);
            for (i, en) in self.chart.entries.iter().enumerate() {
                let (s0, s1) = (en.start.max(b0), (en.start + en.beats).min(b1));
                if s1 <= s0 {
                    continue;
                }
                let sub = Rect::from_x_y_ranges(
                    (r.left() + ((s0 - b0) / bpb) as f32 * cell_w)..=(r.left() + ((s1 - b0) / bpb) as f32 * cell_w),
                    r.y_range(),
                );
                if Some(i) == cur {
                    painter.rect_filled(sub.shrink(3.0), 4.0, C_CHORD.gamma_multiply(0.55));
                } else if i == self.selected && self.playing.is_none() {
                    painter.rect_filled(sub.shrink(3.0), 4.0, C_TENSION.gamma_multiply(0.35));
                }
                let starts_here = en.start >= b0;
                let (text, size) = if starts_here { (en.chord.symbol.clone(), 28.0) } else { ("%".to_string(), 24.0) };
                painter.text(
                    Pos2::new(sub.left() + 12.0, sub.center().y - 8.0),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(size),
                    ink,
                );
                if starts_here {
                    let all = self.chart.scales_of(&self.book, i);
                    let sc = match all.len() {
                        0 => String::new(),
                        1 => all[0].to_string(),
                        n => trf!("{}（+{}）", "{} (+{})", all[0], n - 1),
                    };
                    painter.text(
                        Pos2::new(sub.left() + 13.0, sub.bottom() - 13.0),
                        Align2::LEFT_CENTER,
                        sc,
                        FontId::proportional(14.0),
                        Color32::from_rgb(40, 100, 200),
                    );
                }
                if let Some(p) = click_pos {
                    if sub.contains(p) {
                        clicked = Some(i);
                    }
                }
            }
            // 小节线
            painter.line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.5, ink));
            painter.text(r.left_top() + Vec2::new(4.0, 3.0), Align2::LEFT_TOP, format!("{}", bar + 1), FontId::proportional(11.0), ink.gamma_multiply(0.5));
            if col == 3 || bar == bars - 1 {
                let w = if bar == bars - 1 { 4.0 } else { 1.5 };
                painter.line_segment([r.right_top(), r.right_bottom()], Stroke::new(w, ink));
            }
        }
        // 每行上下的横线
        for row in 0..=rows {
            let y = origin.y + row as f32 * cell_h;
            painter.line_segment([Pos2::new(origin.x, y), Pos2::new(origin.x + width, y)], Stroke::new(0.5, ink.gamma_multiply(0.3)));
        }
        if let Some(i) = clicked {
            self.selected = i;
        }
        ui.add_space(10.0);
        self.keyboard(ui, show);
    }

    fn keyboard(&self, ui: &mut egui::Ui, idx: usize) {
        let e = &self.chart.entries[idx];
        let names = self.chart.scales_of(&self.book, idx);
        let Some(scale) = names.get(self.kb_scale % names.len().max(1)).and_then(|n| self.book.get(n)) else { return };
        let acc = names.first().and_then(|n| self.book.get(n)).unwrap_or(scale);
        let kinds = self.chart.voicings_of(idx);
        let kind = kinds[self.kb_voicing % kinds.len()];
        let voiced: Vec<u8> = voicing::realize(&self.book, &e.chord, acc, kind, 52);
        let held: Vec<u8> = self.held.lock().unwrap().iter().copied().collect();
        let (lo, hi) = (36u8, 84u8); // C2–C6
        let is_black = |n: u8| matches!(n % 12, 1 | 3 | 6 | 8 | 10);
        let whites: Vec<u8> = (lo..=hi).filter(|&n| !is_black(n)).collect();
        let width = ui.available_width().min(1100.0);
        let ww = width / whites.len() as f32;
        let wh = ww * 5.0;
        let (resp, painter) = ui.allocate_painter(Vec2::new(width, wh + 26.0), Sense::hover());
        let top = resp.rect.top();
        let x0 = resp.rect.left();
        let color_of = |n: u8, base: Color32| match role(&e.chord, scale, n % 12) {
            Role::ChordTone => C_CHORD,
            Role::Tension => C_TENSION,
            Role::Avoid => C_AVOID,
            Role::Outside => base,
        };
        let mut white_x = std::collections::HashMap::new();
        for (k, &n) in whites.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(x0 + k as f32 * ww, top), Vec2::new(ww - 1.0, wh));
            painter.rect_filled(r, 3.0, color_of(n, Color32::from_gray(245)));
            painter.rect_stroke(r, 3.0, Stroke::new(1.0, Color32::from_gray(90)), StrokeKind::Inside);
            white_x.insert(n, r);
            if n % 12 == 0 {
                painter.text(
                    Pos2::new(r.center().x, r.bottom() + 12.0),
                    Align2::CENTER_CENTER,
                    format!("C{}", n / 12 - 1),
                    FontId::proportional(12.0),
                    ui.visuals().text_color(),
                );
            }
        }
        let mut rects: Vec<(u8, Rect)> = white_x.iter().map(|(&n, &r)| (n, r)).collect();
        for n in lo..=hi {
            if !is_black(n) {
                continue;
            }
            let left = white_x[&(n - 1)];
            let r = Rect::from_center_size(
                Pos2::new(left.right(), top + wh * 0.31),
                Vec2::new(ww * 0.62, wh * 0.62),
            );
            let c = color_of(n, Color32::from_gray(25));
            let c = if c == Color32::from_gray(25) { c } else { c.gamma_multiply(0.85) };
            painter.rect_filled(r, 2.0, c);
            painter.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::BLACK), StrokeKind::Inside);
            rects.push((n, r));
        }
        for &(n, r) in &rects {
            if role(&e.chord, scale, n % 12) != Role::Outside {
                let fg = if role(&e.chord, scale, n % 12) == Role::Avoid { Color32::WHITE } else { Color32::BLACK };
                let y = if is_black(n) { r.bottom() - ww * 1.0 } else { r.bottom() - ww * 1.05 };
                painter.text(
                    Pos2::new(r.center().x, y),
                    Align2::CENTER_CENTER,
                    degree(&e.chord, n % 12),
                    FontId::proportional((ww * 0.42).clamp(9.0, 15.0)),
                    fg,
                );
            }
        }
        for (n, r) in rects {
            if voiced.contains(&n) {
                painter.circle_filled(Pos2::new(r.center().x, r.bottom() - ww * 0.4), ww * 0.18, Color32::from_gray(20));
                if is_black(n) {
                    painter.circle_filled(Pos2::new(r.center().x, r.bottom() - ww * 0.4), ww * 0.12, Color32::WHITE);
                }
            }
            if held.contains(&n) {
                painter.rect_stroke(r.shrink(1.0), 3.0, Stroke::new(4.0, C_HELD), StrokeKind::Inside);
            }
        }
        ui.horizontal(|ui| {
            ui.colored_label(C_CHORD, tr!("■ 和弦音", "■ Chord tone"));
            ui.colored_label(C_TENSION, tr!("■ 张力音", "■ Tension"));
            ui.colored_label(C_AVOID, tr!("■ 避免音", "■ Avoid note"));
            ui.label(tr!("● 伴奏 voicing", "● Comping voicing"));
            ui.colored_label(C_HELD, tr!("□ 你按的键", "□ Keys you play"));
        });
        if !held.is_empty() {
            let s: Vec<String> = held
                .iter()
                .map(|&n| {
                    let r = match role(&e.chord, scale, n % 12) {
                        Role::ChordTone => tr!("和弦音", "chord tone"),
                        Role::Tension => tr!("张力音", "tension"),
                        Role::Avoid => tr!("避免音", "avoid note"),
                        Role::Outside => tr!("音阶外", "outside"),
                    };
                    format!("{}{} {r}", note_name(n % 12, true), n / 12 - 1)
                })
                .collect();
            ui.label(RichText::new(trf!("你弹的：{}", "You played: {}", s.join("  "))).size(18.0));
        }
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(tr!("MIDI 输入", "MIDI input"));
            let ble_label = tr!("蓝牙（自动找琴）", "Bluetooth (find keyboard)");
            self.midi_sel = self.midi_sel.min(self.midi_ports.len());
            let name = self.midi_ports.get(self.midi_sel).cloned().unwrap_or_else(|| ble_label.into());
            egui::ComboBox::from_id_salt("midi").selected_text(name).show_ui(ui, |ui| {
                for (k, p) in self.midi_ports.iter().enumerate() {
                    ui.selectable_value(&mut self.midi_sel, k, p);
                }
                ui.selectable_value(&mut self.midi_sel, self.midi_ports.len(), ble_label);
            });
            if ui.button(tr!("刷新", "Refresh")).clicked() {
                self.midi_ports = list_midi_inputs();
            }
            self.poll_ble();
            if self.midi_conn.is_some() || self.ble.is_some() {
                if ui.button(tr!("断开", "Disconnect")).clicked() {
                    self.disconnect_midi();
                    self.status = tr!("已断开 MIDI 输入", "MIDI input disconnected").into();
                }
            } else if ui.button(tr!("连接", "Connect")).clicked() {
                let ctx = ui.ctx().clone();
                self.connect_midi(&ctx);
            }
            let mut on = crate::i18n::monitor();
            if ui
                .checkbox(&mut on, tr!("电脑弹出我按的键", "Play my keys"))
                .on_hover_text(tr!(
                    "用软件的钢琴音色弹出 MIDI 键盘按的键，和伴奏从同一个音箱出声。琴自带喇叭的话可以关掉。",
                    "Plays the keys you press on the MIDI keyboard with the app's piano sound, through the same speakers as the band. Turn it off if your keyboard has its own speaker."
                ))
                .changed()
            {
                crate::i18n::set_monitor(on);
                self.sync_monitor();
                if let Err(e) = crate::i18n::save() {
                    self.status = trf!("设置没存上：{e}", "Could not save settings: {e}");
                }
            }
            ui.separator();
            if let Err(e) = &self.sf {
                ui.colored_label(C_AVOID, e);
            }
            ui.label(&self.status);
        });
    }
}

fn circled(i: usize) -> &'static str {
    ["①", "②", "③", "④", "⑤", "⑥", "⑦", "⑧", "⑨", "⑩"].get(i).copied().unwrap_or("·")
}

fn notes_text(notes: &[u8]) -> String {
    notes.iter().map(|&n| format!("{}{}", note_name(n % 12, true), n / 12 - 1)).collect::<Vec<_>>().join(" ")
}

fn list_midi_inputs() -> Vec<String> {
    let Ok(input) = midir::MidiInput::new("jazz-comp-trainer-list") else { return vec![] };
    input.ports().iter().filter_map(|p| input.port_name(p).ok()).collect()
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if let Some(p) = &self.playing {
            if p.pb.finished() {
                self.playing = None;
                self.status = tr!("播放结束", "Playback finished").into();
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
            }
        }
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("bottom").show(ui, |ui| self.bottom_bar(ui));
        egui::Panel::left("left").resizable(true).default_size(330.0).show(ui, |ui| self.left_panel(ui));
        egui::Panel::right("right").resizable(true).default_size(340.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.right_panel(ui));
        });
        egui::CentralPanel::default_margins().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.center(ui));
        });
    }
}

pub fn run(path: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1400.0, 820.0]).with_title("jazz-comp-trainer"),
        ..Default::default()
    };
    eframe::run_native("jazz-comp-trainer", options, Box::new(|cc| Ok(Box::new(App::new(cc, path)))))
        .map_err(|e| trf!("界面启动失败：{e}", "Failed to start the window: {e}").into())
}
