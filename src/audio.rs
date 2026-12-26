use crate::{decoder::{Decoder, Track}, dsp::{Effects, Processor}};
use cpal::{traits::{DeviceTrait, HostTrait, StreamTrait}, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use serde::Serialize;
use std::{collections::VecDeque, io::{ErrorKind, Read}, process::{Child, ChildStdout}, sync::{atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed}, mpsc, Arc, Mutex}, thread, time::Duration};

const WAVE_SAMPLES: usize = 1024;

#[derive(Clone, Debug, Serialize)]
pub struct Device { pub index: usize, pub name: String, pub rate: u32, pub depth: u16, pub channels: u16 }

#[derive(Serialize)]
pub struct OutputChoice {
    index: Option<usize>,
    name: String,
    rate: u32,
    depth: u16,
    rates: Vec<u32>,
    hi_res: Option<u32>,
}

pub fn devices() -> Vec<OutputChoice> {
    let host = cpal::default_host();
    let default = host.default_output_device().and_then(|dev| describe(&dev, None));
    default.into_iter().chain(host.output_devices().ok().into_iter().flatten().enumerate()
        .filter_map(|(index, dev)| describe(&dev, Some(index)))).collect()
}

fn describe(dev: &cpal::Device, index: Option<usize>) -> Option<OutputChoice> {
    let config = dev.default_output_config().ok()?;
    let mut rates = vec![config.sample_rate().0];
    let mut hi_res = (config.sample_format().sample_size() >= 3 && rates[0] >= 88200).then_some(rates[0]);
    for range in dev.supported_output_configs().ok().into_iter().flatten() {
        if range.channels() != config.channels() { continue; }
        let min = range.min_sample_rate().0;
        // Some drivers expose an open-ended range. Keep the selectable buffer sizes bounded.
        let max = range.max_sample_rate().0.min(768000);
        if min > max { continue; }
        rates.extend([44100,48000,88200,96000,176400,192000,352800,384000,max]
            .into_iter().filter(|rate| (min..=max).contains(rate)));
        if range.sample_format().sample_size() >= 3 && max >= 88200 {
            hi_res = hi_res.max(Some(max));
        }
    }
    rates.sort_unstable();
    rates.dedup();
    Some(OutputChoice {
        index, name: dev.name().unwrap_or_else(|_| "Audio device".into()),
        rate: config.sample_rate().0, depth: (config.sample_format().sample_size() * 8) as u16,
        rates, hi_res,
    })
}

#[derive(Clone, Default)]
struct Control {
    effects: Effects,
    revision: u64,
    next: Option<Track>,
    crossfade: f32,
}

struct Shared {
    paused: AtomicBool,
    volume: AtomicU32,
    stop: AtomicBool,
    eof: AtomicBool,
    done: AtomicBool,
    active_id: AtomicU64,
    transition: AtomicU64,
    position_ms: AtomicU64,
    wave_head: AtomicU64,
    visualize: AtomicBool,
    wave: [AtomicU32; WAVE_SAMPLES],
    error: Mutex<Option<String>>,
    device: Mutex<Option<Device>>,
    control: Mutex<Control>,
}

impl Shared {
    fn new() -> Self {
        Self {
            paused: AtomicBool::new(false), volume: AtomicU32::new(0.8_f32.to_bits()), stop: AtomicBool::new(false),
            eof: AtomicBool::new(false), done: AtomicBool::new(false), active_id: AtomicU64::new(0), transition: AtomicU64::new(0),
            position_ms: AtomicU64::new(0), wave_head: AtomicU64::new(0), visualize: AtomicBool::new(false),
            wave: std::array::from_fn(|_| AtomicU32::new(0)),
            error: Mutex::new(None), device: Mutex::new(None), control: Mutex::new(Control::default()),
        }
    }
}

#[derive(Clone, Copy)]
struct Frame { lr: [f32; 2], id: u64, sequence: u64, ms: u64 }

#[derive(Serialize)]
pub struct Status {
    id: u64,
    transition: u64,
    position: f64,
    paused: bool,
    ended: bool,
    error: Option<String>,
    output: Option<Device>,
    wave: Vec<f32>,
}

enum Request { Play(Arc<Shared>, Track, f64, Option<usize>, Option<u32>), Stop }

pub struct Engine {
    tx: mpsc::Sender<Request>,
    current: Arc<Mutex<Arc<Shared>>>,
    settings: Mutex<Control>,
    volume: AtomicU32,
}

impl Engine {
    pub fn new(decoder: Decoder) -> Self {
        let (tx, rx) = mpsc::channel();
        let current = Arc::new(Mutex::new(Arc::new(Shared::new())));
        thread::spawn(move || {
            let mut output = None;
            while let Ok(request) = rx.recv() {
                output.take();
                if let Request::Play(shared, track, offset, device, rate) = request {
                    if shared.stop.load(Relaxed) { continue; }
                    match start(&decoder, &shared, track, offset, device, rate) {
                        Ok(stream) => output = Some(stream),
                        Err(error) => { *shared.error.lock().unwrap() = Some(error); shared.done.store(true, Relaxed); }
                    }
                }
            }
        });
        Self { tx, current, settings: Mutex::new(Control::default()), volume: AtomicU32::new(0.8_f32.to_bits()) }
    }

    pub fn play(&self, track: Track, offset: f64, device: Option<usize>, rate: Option<u32>, paused: bool, next: Option<Track>) -> Result<(), String> {
        let mut current = self.current.lock().unwrap();
        current.stop.store(true, Relaxed);
        let shared = Shared::new();
        let mut control = self.settings.lock().unwrap().clone();
        control.next = next;
        *shared.control.lock().unwrap() = control;
        shared.volume.store(self.volume.load(Relaxed), Relaxed);
        shared.active_id.store(track.id as u64, Relaxed);
        shared.paused.store(paused, Relaxed);
        shared.position_ms.store((offset * 1000.0) as u64, Relaxed);
        let shared = Arc::new(shared);
        *current = Arc::clone(&shared);
        self.tx.send(Request::Play(shared,track,offset,device,rate)).map_err(|e| e.to_string())
    }
    pub fn stop(&self) {
        let mut current = self.current.lock().unwrap();
        current.stop.store(true, Relaxed);
        *current = Arc::new(Shared::new());
        let _ = self.tx.send(Request::Stop);
    }
    pub fn pause(&self, value: bool) { self.current.lock().unwrap().paused.store(value, Relaxed); }
    pub fn volume(&self, value: f32) {
        let value = value.clamp(0.0,1.0).to_bits();
        self.volume.store(value,Relaxed);
        self.current.lock().unwrap().volume.store(value,Relaxed);
    }
    pub fn effects(&self, effects: Effects, crossfade: f32) {
        let current = self.current.lock().unwrap();
        let mut settings = self.settings.lock().unwrap();
        settings.effects = effects;
        settings.crossfade = crossfade.clamp(0.0, 8.0);
        settings.revision = settings.revision.wrapping_add(1);
        let mut running = current.control.lock().unwrap();
        running.effects = settings.effects.clone();
        running.crossfade = settings.crossfade;
        running.revision = settings.revision;
    }
    pub fn next(&self, track: Option<Track>) { self.current.lock().unwrap().control.lock().unwrap().next = track; }
    pub fn status(&self, visualize: bool) -> Status {
        self.display_status(visualize,false)
    }
    pub fn display_status(&self, visualize: bool, glow_only: bool) -> Status {
        let shared = self.current.lock().unwrap().clone();
        let error = shared.error.lock().unwrap().clone();
        let output = shared.device.lock().unwrap().clone();
        shared.visualize.store(visualize,Relaxed);
        let head = shared.wave_head.load(Relaxed) as usize;
        let samples = (0..WAVE_SAMPLES).map(|i| f32::from_bits(shared.wave[head.wrapping_add(i) % WAVE_SAMPLES].load(Relaxed)));
        let wave = if !visualize { Vec::new() } else if glow_only {
            // A single RMS sample has the same energy as the full window for glowLevel.
            let energy: f64 = samples.map(|v| f64::from(v) * f64::from(v)).sum();
            vec![(energy / WAVE_SAMPLES as f64).sqrt() as f32]
        } else { samples.collect() };
        Status { id:shared.active_id.load(Relaxed), transition:shared.transition.load(Relaxed),
            position:shared.position_ms.load(Relaxed) as f64 / 1000.0, paused:shared.paused.load(Relaxed),
            ended:shared.done.load(Relaxed),error,output,wave }
    }
}

fn start(decoder: &Decoder, shared: &Arc<Shared>, track: Track, offset: f64, index: Option<usize>, requested_rate: Option<u32>) -> Result<Stream, String> {
    let host = cpal::default_host();
    let dev = match index {
        Some(index) => host.output_devices().map_err(|e| e.to_string())?.nth(index),
        None => host.default_output_device(),
    }.ok_or("No audio output device is available")?;
    let mut supported = dev.default_output_config().map_err(|e| e.to_string())?;
    if let Some(rate) = requested_rate {
        let format = supported.sample_format();
        let channels = supported.channels();
        if let Ok(configs) = dev.supported_output_configs() {
            let selected = configs.filter(|c| c.channels() == channels && c.min_sample_rate().0 <= rate && c.max_sample_rate().0 >= rate)
                .max_by_key(|c| (c.sample_format().sample_size() >= 3, c.sample_format() == format, c.sample_format().sample_size()));
            if let Some(config) = selected {
                supported = config.with_sample_rate(cpal::SampleRate(rate));
            }
        }
    }
    let rate = supported.sample_rate().0;
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    *shared.device.lock().unwrap() = Some(Device { index:index.unwrap_or_default(),name:dev.name().unwrap_or_else(|_| "Audio device".into()),rate,
        depth:(format.sample_size()*8) as u16,channels:config.channels });
    let (producer, consumer) = RingBuffer::new((rate as usize / 2).max(512));
    let stream = match format {
        SampleFormat::F32 => output::<f32>(&dev,&config,consumer,shared),
        SampleFormat::F64 => output::<f64>(&dev,&config,consumer,shared),
        SampleFormat::I8 => output::<i8>(&dev,&config,consumer,shared),
        SampleFormat::I16 => output::<i16>(&dev,&config,consumer,shared),
        SampleFormat::I32 => output::<i32>(&dev,&config,consumer,shared),
        SampleFormat::I64 => output::<i64>(&dev,&config,consumer,shared),
        SampleFormat::U8 => output::<u8>(&dev,&config,consumer,shared),
        SampleFormat::U16 => output::<u16>(&dev,&config,consumer,shared),
        SampleFormat::U32 => output::<u32>(&dev,&config,consumer,shared),
        SampleFormat::U64 => output::<u64>(&dev,&config,consumer,shared),
        _ => return Err(format!("Unsupported device sample format: {format:?}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    let shared = Arc::clone(shared);
    let decoder = decoder.clone();
    thread::spawn(move || {
        if let Err(error) = fill(producer, &decoder, &shared, track, rate, offset) {
            *shared.error.lock().unwrap() = Some(error);
        }
        shared.eof.store(true, Relaxed);
    });
    Ok(stream)
}

fn output<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: &StreamConfig, mut consumer: Consumer<Frame>, shared: &Arc<Shared>) -> Result<Stream, String> {
    let shared = Arc::clone(shared);
    let errors = Arc::clone(&shared);
    let channels = usize::from(config.channels);
    let mut head = 0_usize;
    device.build_output_stream(config, move |out: &mut [T], _| {
        if shared.stop.load(Relaxed) || shared.paused.load(Relaxed) {
            out.fill(T::EQUILIBRIUM);
            return;
        }
        let power = f32::from_bits(shared.volume.load(Relaxed));
        let visualize = shared.visualize.load(Relaxed);
        let mut clock = None;
        for target in out.chunks_mut(channels) {
            let Ok(frame) = consumer.pop() else {
                target.fill(T::EQUILIBRIUM);
                if shared.eof.load(Relaxed) { shared.done.store(true, Relaxed); }
                continue;
            };
            write_frame(target, frame.lr, power);
            if visualize {
                shared.wave[head % WAVE_SAMPLES].store(((frame.lr[0] + frame.lr[1]) * 0.5).to_bits(),Relaxed);
                head = head.wrapping_add(1);
            }
            clock = Some(frame);
        }
        if let Some(frame) = clock {
            shared.active_id.store(frame.id,Relaxed);
            shared.position_ms.store(frame.ms,Relaxed);
            shared.transition.store(frame.sequence,Relaxed);
            shared.wave_head.store(head as u64,Relaxed);
        }
    }, move |error| {
        *errors.error.lock().unwrap() = Some(format!("Audio output failed: {error}"));
        errors.done.store(true,Relaxed);
        errors.stop.store(true,Relaxed);
    }, None).map_err(|e| e.to_string())
}

pub fn write_frame<T: Sample + FromSample<f32>>(target: &mut [T], lr: [f32; 2], volume: f32) {
    if target.len() == 1 { target[0] = T::from_sample((lr[0] + lr[1]) * 0.5 * volume); }
    if target.len() >= 2 {
        target[0] = T::from_sample(lr[0] * volume);
        target[1] = T::from_sample(lr[1] * volume);
        target[2..].fill(T::EQUILIBRIUM);
    }
}

struct Reader {
    child: Child,
    stdout: ChildStdout,
    block: [u8; 8192],
    cursor: usize,
    len: usize,
}

impl Reader {
    fn open(decoder: &Decoder, track: &Track, offset: f64, rate: u32, speed: f32) -> Result<Self,String> {
        let mut child = decoder.pcm(track,offset,rate,speed)?;
        let stdout = child.stdout.take().ok_or("Decoder output could not be opened")?;
        Ok(Self { child, stdout, block:[0;8192], cursor:0, len:0 })
    }
    fn frame(&mut self) -> Result<Option<[f32; 2]>,String> {
        if self.cursor == self.len {
            self.len = 0;
            self.cursor = 0;
            while self.len < 8 || self.len % 8 != 0 {
                match self.stdout.read(&mut self.block[self.len..]) {
                    Ok(0) if self.len == 0 => return Ok(None),
                    Ok(0) => return Err("Truncated audio stream".into()),
                    Ok(n) => self.len += n,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e.to_string()),
                }
            }
        }
        let read = |i| f32::from_le_bytes(self.block[i..i+4].try_into().unwrap());
        let frame = [read(self.cursor),read(self.cursor+4)];
        self.cursor += 8;
        Ok(Some(frame))
    }
}

impl Drop for Reader {
    fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); }
}

fn send(producer: &mut Producer<Frame>, shared: &Shared, frame: Frame) -> bool {
    while !shared.stop.load(Relaxed) {
        if producer.push(frame).is_ok() { return true; }
        thread::sleep(Duration::from_millis(4));
    }
    false
}

fn fill(mut producer: Producer<Frame>, decoder: &Decoder, shared: &Shared, mut track: Track, rate: u32, mut offset: f64) -> Result<(), String> {
    let mut settings = shared.control.lock().unwrap().clone();
    let mut source = Reader::open(decoder,&track,offset,rate,settings.effects.speed)?;
    let mut initial_frames = 0_usize;
    for sequence in 0.. {
        let speed = settings.effects.speed.clamp(0.5,2.0);
        let mut processor = Processor::new(settings.effects.clone(),rate,track.replay_gain);
        let mut index = initial_frames;
        // The outgoing track, speed and origin stay fixed throughout this tail.
        let position_at = |i: usize| offset + (i as f64 / rate as f64) * f64::from(speed);
        let frame_at = |lr, i| Frame { lr, id:track.id as u64, sequence, ms:(position_at(i)*1000.0) as u64 };
        let mut tail: VecDeque<[f32; 2]> = VecDeque::new();
        let mut tail_limit = 0;
        while let Some(lr) = source.frame()? {
            if shared.stop.load(Relaxed) { return Ok(()); }
            if index % 512 == 0 || index == initial_frames {
                let live = shared.control.lock().unwrap();
                if settings.revision != live.revision {
                    settings.revision = live.revision;
                    settings.effects = live.effects.clone();
                    processor = Processor::new(settings.effects.clone(),rate,track.replay_gain);
                }
                tail_limit = if live.next.is_some() && track.duration > 0.0 &&
                    position_at(index) >= track.duration - f64::from(live.crossfade) * f64::from(speed) - 0.04 {
                    (live.crossfade * rate as f32) as usize
                } else { 0 };
            }
            let lr = processor.frame(lr,position_at(index),track.duration);
            if tail_limit == 0 && tail.is_empty() {
                if !send(&mut producer,shared,frame_at(lr,index)) { return Ok(()); }
            } else {
                tail.push_back(lr);
                while tail.len() > tail_limit {
                    let oldest = index + 1 - tail.len();
                    if !send(&mut producer,shared,frame_at(tail.pop_front().unwrap(),oldest)) { return Ok(()); }
                }
            }
            index += 1;
        }
        if !source.child.wait().map_err(|e| e.to_string())?.success() || index == 0 {
            return Err(format!("Could not decode {}",track.title));
        }
        let tail_start = index - tail.len();
        let anticipated = { shared.control.lock().unwrap().next.take() };
        let Some(next) = anticipated else {
            for (i,lr) in tail.into_iter().enumerate() {
                if !send(&mut producer,shared,frame_at(lr,tail_start+i)) { return Ok(()); }
            }
            return Ok(());
        };
        settings = shared.control.lock().unwrap().clone();
        let mut next_source = Reader::open(decoder,&next,0.0,rate,settings.effects.speed)?;
        let length = tail.len().max(1) as f32;
        let mut incoming = Processor::new(settings.effects.clone(),rate,next.replay_gain);
        initial_frames = 0;
        for (i, outgoing) in tail.into_iter().enumerate() {
            let mut frame = frame_at(outgoing,tail_start+i);
            if let Some(lr) = next_source.frame()? {
                let blend = (i+1) as f32 / length;
                let lr = incoming.frame(lr, i as f64 / rate as f64 * f64::from(settings.effects.speed), next.duration);
                for (ch, value) in lr.into_iter().enumerate() {
                    frame.lr[ch] = (frame.lr[ch]*(1.0-blend).sqrt() + value*blend.sqrt()).clamp(-1.0,1.0);
                }
                initial_frames += 1;
            }
            if !send(&mut producer,shared,frame) { return Ok(()); }
        }
        source = next_source;
        track = next;
        offset = 0.0;
    }
    Ok(())
}

#[test]
fn crossfade_keeps_the_outgoing_clock_and_advances_the_successor() {
    use std::path::PathBuf;
    let decoder = Decoder::at(&PathBuf::from(std::env::var_os("AETHER_CODEC_DIR").unwrap()));
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("constant.pcm");
    let wav = dir.path().join("constant.wav");
    std::fs::write(&raw,8192_i16.to_le_bytes().repeat(2 * 4800)).unwrap();
    let status = crate::decoder::command(&decoder.ffmpeg)
        .args(["-nostdin","-v","error","-f","s16le","-ar","48000","-ac","2","-i"])
        .arg(raw).args(["-c:a","pcm_s16le"]).arg(&wav).status().unwrap();
    assert!(status.success());
    let mut first = decoder.probe(&wav).unwrap();
    first.id = 1;
    let mut second = first.clone();
    second.id = 2;
    for overlap in [0_usize,1200] {
        let shared = Shared::new();
        shared.control.lock().unwrap().next = Some(second.clone());
        shared.control.lock().unwrap().crossfade = overlap as f32 / 48000.0;
        let (producer,mut consumer) = RingBuffer::new(10000);
        fill(producer,&decoder,&shared,first.clone(),48000,0.0).unwrap();
        for i in 0..9600-overlap {
            let frame = consumer.pop().unwrap();
            let incoming = i >= 4800;
            let index = if incoming { i - 4800 + overlap } else { i };
            assert_eq!((frame.id,frame.sequence),if incoming { (2,1) } else { (1,0) });
            assert_eq!(frame.ms,(index as f64 / 48000.0 * 1000.0) as u64);
            let expected = if !incoming && i >= 4800-overlap {
                let blend = (i+1-(4800-overlap)) as f32 / overlap as f32;
                0.25 * ((1.0-blend).sqrt() + blend.sqrt())
            } else { 0.25 };
            assert!(frame.lr.iter().all(|sample| (sample-expected).abs() < 0.00001));
        }
        assert!(consumer.pop().is_err());
    }
}

