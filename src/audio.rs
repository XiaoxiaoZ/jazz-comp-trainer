//! 音频引擎：rustysynth（SoundFont 合成）+ cpal（声卡输出）。
//! 事件在播放前全部排好，音频回调里按采样点精确触发，所以节奏不受主线程影响。

use std::error::Error;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};

use crate::arrange::{self, Note, CH_BASS, CH_COMP, PROG_BASS, PROG_PIANO};

#[derive(Clone, Copy, Debug)]
enum Ev {
    On { ch: u8, key: u8, vel: u8 },
    Off { ch: u8, key: u8 },
}

struct State {
    synth: Synthesizer,
    events: Vec<(u64, Ev)>,
    next: usize,
    left: Vec<f32>,
    right: Vec<f32>,
}

/// 正在播放的一首。`position()` 给出当前播到第几拍（直拍，含预备拍）。
pub struct Playback {
    _stream: cpal::Stream,
    pos: Arc<AtomicU64>,
    done: Arc<AtomicBool>,
    sample_rate: f64,
    tempo: f64,
    swing: f64,
}

impl Playback {
    pub fn finished(&self) -> bool {
        self.done.load(Ordering::Relaxed)
    }

    /// 当前拍（把 swing 反算回直拍，只用于显示，精度到半拍足够）。
    pub fn beat(&self) -> f64 {
        let secs = self.pos.load(Ordering::Relaxed) as f64 / self.sample_rate;
        secs * self.tempo / 60.0
    }

    pub fn swing(&self) -> f64 {
        self.swing
    }
}

/// 整体增益（rustysynth 内部主音量是 0.5，输出偏小），再用 tanh 软限幅防止爆音。
const GAIN: f32 = 2.5;

fn out(x: f32) -> f32 {
    (x * GAIN).tanh()
}

/// 音色和各声部音量（CC7）。
fn setup_channels(synth: &mut Synthesizer) {
    use crate::arrange::CH_DRUMS;
    synth.process_midi_message(CH_COMP as i32, 0xC0, PROG_PIANO as i32, 0);
    synth.process_midi_message(CH_BASS as i32, 0xC0, PROG_BASS as i32, 0);
    synth.process_midi_message(CH_COMP as i32, 0xB0, 7, 92);
    synth.process_midi_message(CH_BASS as i32, 0xB0, 7, 100);
    synth.process_midi_message(CH_DRUMS as i32, 0xB0, 7, 127);
}

pub fn load_soundfont(path: &str) -> Result<Arc<SoundFont>, Box<dyn Error>> {
    let mut f = std::fs::File::open(path).map_err(|e| trf!("打不开音色库 {path}：{e}", "cannot open SoundFont {path}: {e}"))?;
    Ok(Arc::new(SoundFont::new(&mut f).map_err(|e| trf!("音色库格式不对：{e:?}", "invalid SoundFont: {e:?}"))?))
}

/// 开始播放。`end_beat` 是最后一拍（直拍），播完再留 2 秒余音。
pub fn play(
    sf: &Arc<SoundFont>,
    notes: &[Note],
    end_beat: f64,
    tempo: f64,
    swing: f64,
) -> Result<Playback, Box<dyn Error>> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or(tr!("没有声音输出设备", "no audio output device"))?;
    let supported = device.default_output_config()?;
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(trf!("声卡默认格式是 {:?}，目前只支持 f32", "the sound card's default format is {:?}; only f32 is supported", supported.sample_format()).into());
    }
    let config = supported.config();
    let sr = config.sample_rate as f64;
    let channels = config.channels as usize;

    let mut synth = Synthesizer::new(sf, &SynthesizerSettings::new(sr as i32))
        .map_err(|e| trf!("合成器初始化失败：{e:?}", "synthesizer init failed: {e:?}"))?;
    setup_channels(&mut synth);

    // 拍 → 采样点
    let spb = 60.0 / tempo * sr;
    let at = |beat: f64| (arrange::swing_beat(beat, swing) * spb).round() as u64;
    let mut events: Vec<(u64, Ev)> = Vec::with_capacity(notes.len() * 2);
    for n in notes {
        let on = at(n.beat);
        let off = on + (n.dur * spb).round() as u64;
        events.push((on, Ev::On { ch: n.ch, key: n.key, vel: n.vel }));
        events.push((off, Ev::Off { ch: n.ch, key: n.key }));
    }
    // 同一时刻先关后开，免得重复音被立刻掐掉
    events.sort_by_key(|(t, e)| (*t, matches!(e, Ev::On { .. })));
    let end_sample = (end_beat * spb) as u64 + (2.0 * sr) as u64;

    let state = Arc::new(Mutex::new(State { synth, events, next: 0, left: vec![0.0; 4096], right: vec![0.0; 4096] }));
    let pos = Arc::new(AtomicU64::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let (st, p, d) = (state.clone(), pos.clone(), done.clone());

    let stream = device.build_output_stream::<f32, _, _>(
        config,
        move |data: &mut [f32], _| {
            let mut s = st.lock().unwrap();
            let s = &mut *s;
            let frames = data.len() / channels;
            if s.left.len() < frames {
                s.left.resize(frames, 0.0);
                s.right.resize(frames, 0.0);
            }
            let mut now = p.load(Ordering::Relaxed);
            let mut done_frames = 0;
            while done_frames < frames {
                // 触发到期的事件
                while s.next < s.events.len() && s.events[s.next].0 <= now {
                    match s.events[s.next].1 {
                        Ev::On { ch, key, vel } => s.synth.note_on(ch as i32, key as i32, vel as i32),
                        Ev::Off { ch, key } => s.synth.note_off(ch as i32, key as i32),
                    }
                    s.next += 1;
                }
                let until = s.events.get(s.next).map(|e| e.0).unwrap_or(u64::MAX);
                let n = ((until - now) as usize).min(frames - done_frames).max(1);
                let (l, r) = (&mut s.left[done_frames..done_frames + n], &mut s.right[done_frames..done_frames + n]);
                s.synth.render(l, r);
                done_frames += n;
                now += n as u64;
            }
            for i in 0..frames {
                let frame = &mut data[i * channels..(i + 1) * channels];
                for (c, x) in frame.iter_mut().enumerate() {
                    *x = out(if c % 2 == 0 { s.left[i] } else { s.right[i] });
                }
            }
            p.store(now, Ordering::Relaxed);
            if now >= end_sample {
                d.store(true, Ordering::Relaxed);
            }
        },
        |e| eprintln!("{}", trf!("音频出错：{e}", "audio error: {e}")),
        None,
    )?;
    stream.play()?;
    Ok(Playback { _stream: stream, pos, done, sample_rate: sr, tempo, swing })
}

/// 离线渲染成 16-bit 立体声 WAV（44.1 kHz），用同样的事件排法。返回 (时长秒, 峰值 0..1)。
pub fn render_wav(
    sf: &Arc<SoundFont>,
    notes: &[Note],
    end_beat: f64,
    tempo: f64,
    swing: f64,
    path: &str,
) -> Result<(f64, f32), Box<dyn Error>> {
    let sr = 44_100.0;
    let mut synth = Synthesizer::new(sf, &SynthesizerSettings::new(sr as i32))
        .map_err(|e| trf!("合成器初始化失败：{e:?}", "synthesizer init failed: {e:?}"))?;
    setup_channels(&mut synth);
    let spb = 60.0 / tempo * sr;
    let at = |beat: f64| (arrange::swing_beat(beat, swing) * spb).round() as u64;
    let mut events: Vec<(u64, Ev)> = Vec::new();
    for n in notes {
        let on = at(n.beat);
        events.push((on, Ev::On { ch: n.ch, key: n.key, vel: n.vel }));
        events.push((on + (n.dur * spb).round() as u64, Ev::Off { ch: n.ch, key: n.key }));
    }
    events.sort_by_key(|(t, e)| (*t, matches!(e, Ev::On { .. })));
    let total = (end_beat * spb) as u64 + (2.0 * sr) as u64;
    let mut pcm: Vec<i16> = Vec::with_capacity(total as usize * 2);
    let (mut l, mut r) = (vec![0f32; 512], vec![0f32; 512]);
    let mut now = 0u64;
    let mut next = 0;
    let mut peak = 0f32;
    while now < total {
        while next < events.len() && events[next].0 <= now {
            match events[next].1 {
                Ev::On { ch, key, vel } => synth.note_on(ch as i32, key as i32, vel as i32),
                Ev::Off { ch, key } => synth.note_off(ch as i32, key as i32),
            }
            next += 1;
        }
        let until = events.get(next).map(|e| e.0).unwrap_or(u64::MAX);
        let n = ((until - now) as usize).min(512).min((total - now) as usize).max(1);
        synth.render(&mut l[..n], &mut r[..n]);
        for i in 0..n {
            let (a, b) = (out(l[i]), out(r[i]));
            peak = peak.max(a.abs()).max(b.abs());
            pcm.push((a * 32767.0) as i16);
            pcm.push((b * 32767.0) as i16);
        }
        now += n as u64;
    }
    let data_len = (pcm.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&2u16.to_le_bytes()); // 立体声
    w.extend_from_slice(&(sr as u32).to_le_bytes());
    w.extend_from_slice(&((sr as u32) * 4).to_le_bytes());
    w.extend_from_slice(&4u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        w.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, w)?;
    Ok((total as f64 / sr, peak))
}

/// 实时监听：把 MIDI 键盘按的键用软件的钢琴音色弹出来。和伴奏用各自的输出流，互不影响。
/// MIDI 回调把原始消息放进 `queue`，音频回调每块开头取出来送进合成器。
pub type LiveQueue = Arc<Mutex<Vec<[u8; 3]>>>;

pub struct Live {
    _stream: cpal::Stream,
}

/// 只转发这几类消息（通道一律换成钢琴所在的通道 0）：音符开/关、控制器（延音踏板等）。
pub fn live_message(msg: &[u8]) -> Option<[u8; 3]> {
    if msg.len() < 3 {
        return None;
    }
    let kind = msg[0] & 0xF0;
    matches!(kind, 0x80 | 0x90 | 0xB0).then(|| [kind, msg[1] & 0x7F, msg[2] & 0x7F])
}

pub fn live(sf: &Arc<SoundFont>, queue: LiveQueue) -> Result<Live, Box<dyn Error>> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or(tr!("没有声音输出设备", "no audio output device"))?;
    let supported = device.default_output_config()?;
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(trf!("声卡默认格式是 {:?}，目前只支持 f32", "the sound card's default format is {:?}; only f32 is supported", supported.sample_format()).into());
    }
    let config = supported.config();
    let channels = config.channels as usize;
    let mut synth = Synthesizer::new(sf, &SynthesizerSettings::new(config.sample_rate as i32))
        .map_err(|e| trf!("合成器初始化失败：{e:?}", "synthesizer init failed: {e:?}"))?;
    synth.process_midi_message(0, 0xC0, PROG_PIANO as i32, 0);
    synth.process_midi_message(0, 0xB0, 7, 100);
    queue.lock().unwrap().clear();
    let (mut left, mut right) = (vec![0.0f32; 4096], vec![0.0f32; 4096]);
    let stream = device.build_output_stream::<f32, _, _>(
        config,
        move |data: &mut [f32], _| {
            for [kind, d1, d2] in std::mem::take(&mut *queue.lock().unwrap()) {
                synth.process_midi_message(0, kind as i32, d1 as i32, d2 as i32);
            }
            let frames = data.len() / channels;
            if left.len() < frames {
                left.resize(frames, 0.0);
                right.resize(frames, 0.0);
            }
            synth.render(&mut left[..frames], &mut right[..frames]);
            for i in 0..frames {
                for (c, x) in data[i * channels..(i + 1) * channels].iter_mut().enumerate() {
                    *x = out(if c % 2 == 0 { left[i] } else { right[i] });
                }
            }
        },
        |e| eprintln!("{}", trf!("音频出错：{e}", "audio error: {e}")),
        None,
    )?;
    stream.play()?;
    Ok(Live { _stream: stream })
}

#[cfg(test)]
mod live_tests {
    use super::live_message;

    #[test]
    fn forwards_notes_and_pedal_on_piano_channel() {
        assert_eq!(live_message(&[0x9F, 60, 127]), Some([0x90, 60, 127])); // ch16 音符 → ch1
        assert_eq!(live_message(&[0x80, 60, 0]), Some([0x80, 60, 0]));
        assert_eq!(live_message(&[0xB0, 64, 127]), Some([0xB0, 64, 127])); // 延音踏板
        assert_eq!(live_message(&[0xE0, 0, 64]), None); // 弯音不转发
        assert_eq!(live_message(&[0xF8]), None); // 时钟
    }
}
