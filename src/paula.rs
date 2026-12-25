//! Paula playback of PCM supplied by the player or prepared from their AUDIOT.
use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::time::Instant;

use amiga::rt::os::{
    AbortIO, AllocMem, Base, CheckIO, CloseDevice, CreateIORequest, CreateMsgPort, DeleteIORequest, DeleteMsgPort, FreeMem, MEMF_CHIP, MsgPort, OpenDevice, WaitIO,
};
use wolf_core::world::Event;

use crate::game::{Game, Stage};
use crate::{paula_cache, sound};

const BANKS: usize = 3;
const CHUNK: usize = 8192;
const EFFECT_BYTES: usize = 65_536;
const CHIP_BYTES: usize = BANKS * CHUNK + EFFECT_BYTES;
const REQUESTS: usize = 1 + BANKS * 2 + 2;
const EFFECT: usize = REQUESTS - 2;
const CLOCK: u32 = 3_546_895;
const CMD_WRITE: u16 = 3;
const ADIOF_PERVOL: u8 = 1 << 4;

static AUDIO: Base = Base::new();
amiga::library! { [AUDIO.get()]
    fn BeginIO(request: *mut IoAudio = "a1") = -30;
}

#[repr(C)]
struct IoAudio {
    message: [u16; 10],
    device: *mut c_void,
    unit: u32,
    command: u16,
    flags: u8,
    error: i8,
    key: i16,
    data: *mut u8,
    length: u32,
    period: u16,
    volume: u16,
    cycles: u16,
    write_message: [u16; 10],
}
const _: () = assert!(size_of::<IoAudio>() == 68);

struct Device {
    port: *mut MsgPort,
    requests: [*mut IoAudio; REQUESTS],
    pending: [bool; REQUESTS],
    chip: *mut u8,
    open: bool,
}

impl Device {
    fn open() -> Option<Self> {
        let mut device = Self {
            port: null_mut(),
            requests: [null_mut(); REQUESTS],
            pending: [false; REQUESTS],
            chip: null_mut(),
            open: false,
        };
        unsafe {
            device.port = CreateMsgPort();
            if device.port.is_null() {
                return None;
            }
            device.chip = AllocMem(CHIP_BYTES as u32, MEMF_CHIP);
            if device.chip.is_null() {
                return None;
            }
            for request in &mut device.requests {
                *request = CreateIORequest(device.port, size_of::<IoAudio>() as u32).cast();
                if request.is_null() {
                    return None;
                }
            }
            let mut mask = [15u8];
            let main = device.requests[0];
            ((*main).data, (*main).length) = (mask.as_mut_ptr(), 1);
            if OpenDevice(c"audio.device".as_ptr(), 0, main.cast(), 0) != 0 {
                return None;
            }
            device.open = true;
            AUDIO.set((*main).device);
            for &request in &device.requests[1..] {
                ((*request).device, (*request).key) = ((*main).device, (*main).key);
            }
        }
        Some(device)
    }

    fn buffer(&mut self, offset: usize, len: usize) -> &mut [u8] {
        assert!(offset + len <= CHIP_BYTES);
        // Only used after waiting for every request that used this region.
        unsafe { std::slice::from_raw_parts_mut(self.chip.add(offset), len) }
    }

    fn play(&mut self, request: usize, voice: u8, offset: usize, len: usize, rate: u32, volume: u16) {
        debug_assert!(!self.pending[request] && len % 2 == 0 && offset + len <= CHIP_BYTES && rate > 0);
        unsafe {
            let io = &mut *self.requests[request];
            (io.unit, io.command, io.flags, io.cycles) = (1 << voice, CMD_WRITE, ADIOF_PERVOL, 1);
            (io.data, io.length) = (self.chip.add(offset), len as u32);
            (io.period, io.volume) = (((CLOCK + rate / 2) / rate).clamp(124, 65535) as u16, volume);
            // Exec's SendIO clears the audio-specific period/volume flag.
            BeginIO(self.requests[request]);
        }
        self.pending[request] = true;
    }

    fn done(&self, request: usize) -> bool {
        !self.pending[request] || unsafe { !CheckIO(self.requests[request].cast()).is_null() }
    }

    fn clear(&mut self, request: usize) {
        if self.pending[request] {
            unsafe {
                if !self.done(request) {
                    AbortIO(self.requests[request].cast());
                }
                WaitIO(self.requests[request].cast());
            }
            self.pending[request] = false;
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        for request in 1..REQUESTS {
            self.clear(request);
        }
        unsafe {
            if self.open {
                CloseDevice(self.requests[0].cast());
            }
            for &request in &self.requests {
                if !request.is_null() {
                    DeleteIORequest(request.cast());
                }
            }
            if !self.port.is_null() {
                DeleteMsgPort(self.port);
            }
            if !self.chip.is_null() {
                FreeMem(self.chip, CHIP_BYTES as u32);
            }
        }
    }
}

pub struct Player {
    device: Device,
    folder: PathBuf,
    song: String,
    stream: Option<File>,
    oldest: usize,
    priority: u16,
    pub underruns: u32,
    pub starts: u32,
    pub effects: u32,
    rendered_effects: HashMap<String, Vec<u8>>,
}

impl Player {
    pub fn open(folder: PathBuf, data: &wolf_core::data::WolfData) -> Option<Self> {
        let device = Device::open()?;
        let started = Instant::now();
        let rendered_effects: HashMap<_, _> = data
            .audio
            .effects
            .keys()
            .filter_map(|name| {
                let path = paula_cache::file(&folder, "effect", name)?;
                let bytes = std::fs::read(path).ok()?;
                Some((name.clone(), bytes))
            })
            .collect();
        let fast_bytes: usize = rendered_effects.values().map(Vec::len).sum();
        println!("audio_chip_bytes={CHIP_BYTES}");
        println!("audio_effect_bytes={fast_bytes} load_ms={}", started.elapsed().as_millis());
        Some(Self {
            device,
            folder,
            song: String::new(),
            stream: None,
            oldest: 0,
            priority: 0,
            underruns: 0,
            starts: 0,
            effects: 0,
            rendered_effects,
        })
    }

    fn music(&mut self, name: &str) -> io::Result<()> {
        if !self.song.eq_ignore_ascii_case(name) {
            for request in 1..EFFECT {
                self.device.clear(request);
            }
            self.stream = None;
            self.oldest = 0;
            self.song = name.to_ascii_lowercase();
            let Some(path) = paula_cache::file(&self.folder, "music", &self.song) else {
                return Ok(());
            };
            let start = Instant::now();
            let stream = File::open(path)?;
            if stream.metadata()?.len() < 2 {
                return Ok(());
            }
            self.stream = Some(stream);
            for bank in 0..BANKS {
                self.queue(bank)?;
            }
            self.starts += 1;
            println!("music={} queued in {} ms", self.song, start.elapsed().as_millis());
        } else if self.stream.is_some() {
            if (1..EFFECT).all(|request| self.device.done(request)) {
                self.underruns += 1;
            }
            for _ in 0..BANKS {
                if !(self.device.done(1 + self.oldest * 2) && self.device.done(2 + self.oldest * 2)) {
                    break;
                }
                self.queue(self.oldest)?;
                self.oldest = (self.oldest + 1) % BANKS;
            }
        }
        Ok(())
    }

    fn queue(&mut self, bank: usize) -> io::Result<()> {
        let (first, offset) = (1 + bank * 2, CHUNK * bank);
        self.device.clear(first);
        self.device.clear(first + 1);
        let stream = self.stream.as_mut().expect("music stream");
        let buffer = self.device.buffer(offset, CHUNK);
        let mut filled = 0;
        while filled < buffer.len() {
            let read = stream.read(&mut buffer[filled..])?;
            if read == 0 {
                stream.seek(SeekFrom::Start(0))?;
                let read = stream.read(&mut buffer[filled..])?;
                if read == 0 {
                    return Err(io::Error::other("Empty music stream"));
                }
                filled += read;
            } else {
                filled += read;
            }
        }
        self.device.play(first, 0, offset, CHUNK, paula_cache::RATE, 31);
        self.device.play(first + 1, 1, offset, CHUNK, paula_cache::RATE, 31);
        Ok(())
    }

    pub fn update(&mut self, game: &mut Game, stage: Stage) {
        if let Err(error) = self.music(sound::song(game, stage).unwrap_or_default()) {
            eprintln!("Paula music {}: {error}", self.song);
            self.stream = None;
        }
        if !game.profile.effects && !game.profile.digitized {
            self.device.clear(EFFECT);
            self.device.clear(EFFECT + 1);
            game.heard.clear();
            return;
        }
        for event in game.heard.drain(..) {
            let Event::Sound { cue, at } = event else { continue };
            let name = sound::name(&cue).to_ascii_lowercase();
            let effect = game.data.audio.effects.get(&name);
            let priority = effect.map_or_else(|| if at.is_some() { 30 } else { 60 }, |effect| effect.priority);
            if priority < self.priority && !(self.device.done(EFFECT) && self.device.done(EFFECT + 1)) {
                continue;
            }

            let digital = sound::digitized(&game.data, &name).filter(|_| game.profile.digitized);
            let (samples, rate) = if let Some(samples) = digital {
                (samples, game.data.vswap.options.sample_rate)
            } else {
                let Some(pcm) = self.rendered_effects.get(&name).filter(|_| game.profile.effects) else { continue };
                (&pcm[..], paula_cache::RATE)
            };
            let (left, right) = sound::levels(game.at, game.yaw, at);
            let len = samples.len().min(EFFECT_BYTES);
            if len == 0 || left + right == 0 {
                continue;
            }
            let offset = BANKS * CHUNK;
            self.device.clear(EFFECT);
            self.device.clear(EFFECT + 1);
            let padded = len.next_multiple_of(2);
            let buffer = self.device.buffer(offset, padded);
            if digital.is_some() {
                for (to, &from) in buffer[..len].iter_mut().zip(samples) {
                    *to = from ^ 128;
                }
            } else {
                buffer[..len].copy_from_slice(&samples[..len]);
            }
            buffer[len..].fill(0);
            self.device.play(EFFECT, 3, offset, padded, rate, left);
            self.device.play(EFFECT + 1, 2, offset, padded, rate, right);
            self.priority = priority;
            self.effects += 1;
        }
    }
}
