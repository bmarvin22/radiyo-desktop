use std::io::{Seek, SeekFrom, Write};
use std::num::NonZero;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::model::Station;

/// What the player bar and the now-playing panel show.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Connecting,
    Playing,
    Paused,
    Retrying(u32),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub phase: Phase,
    pub station_id: Option<String>,
    /// A session is being written to disk right now.
    pub recording: bool,
    /// The file of the running recording.
    pub record_path: Option<String>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            station_id: None,
            recording: false,
            record_path: None,
        }
    }
}

enum Cmd {
    Play(Station),
    Pause,
    Resume,
    Toggle,
    Stop,
    Volume(f32),
}

/// One audio session for the whole app. A dedicated thread owns the device and
/// the player; the UI sends commands and polls a snapshot.
pub struct Audio {
    cmd: Sender<Cmd>,
    now: Arc<Mutex<Snapshot>>,
    recording: Arc<AtomicBool>,
    record_path: Arc<Mutex<Option<String>>>,
}

impl Audio {
    pub fn new(volume: f32) -> Self {
        let (cmd, rx) = mpsc::channel();
        let now = Arc::new(Mutex::new(Snapshot::default()));
        let shared = now.clone();
        let recording = Arc::new(AtomicBool::new(false));
        let record_path = Arc::new(Mutex::new(None));
        let flag = recording.clone();
        let path = record_path.clone();
        std::thread::Builder::new()
            .name("radiyo-audio".into())
            .spawn(move || run(rx, shared, volume, flag, path))
            .ok();
        Self {
            cmd,
            now,
            recording,
            record_path,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut snapshot = self.now.lock().map(|s| s.clone()).unwrap_or_default();
        snapshot.recording = self.recording.load(Ordering::Relaxed);
        snapshot.record_path = self.record_path.lock().ok().and_then(|p| p.clone());
        snapshot
    }

    /// Start or stop writing the decoded stream to a WAV file.
    pub fn set_recording(&self, on: bool) {
        self.recording.store(on, Ordering::Relaxed);
        if !on {
            if let Ok(mut path) = self.record_path.lock() {
                *path = None;
            }
        }
    }

    pub fn recording(&self) -> bool {
        self.recording.load(Ordering::Relaxed)
    }

    pub fn play(&self, station: Station) {
        let _ = self.cmd.send(Cmd::Play(station));
    }

    pub fn toggle(&self) {
        let _ = self.cmd.send(Cmd::Toggle);
    }

    pub fn pause(&self) {
        let _ = self.cmd.send(Cmd::Pause);
    }

    pub fn resume(&self) {
        let _ = self.cmd.send(Cmd::Resume);
    }

    pub fn stop(&self) {
        let _ = self.cmd.send(Cmd::Stop);
    }

    pub fn set_volume(&self, volume: f32) {
        let _ = self.cmd.send(Cmd::Volume(volume));
    }
}

fn set_phase(now: &Arc<Mutex<Snapshot>>, phase: Phase, station_id: Option<String>) {
    if let Ok(mut state) = now.lock() {
        state.phase = phase;
        if station_id.is_some() {
            state.station_id = station_id;
        }
    }
}

/// Backoff, in seconds, matching the mobile app: 1, 2, 4, 8, 16.
const BACKOFF: [u64; 5] = [1, 2, 4, 8, 16];

fn run(
    rx: Receiver<Cmd>,
    now: Arc<Mutex<Snapshot>>,
    mut volume: f32,
    recording: Arc<AtomicBool>,
    record_path: Arc<Mutex<Option<String>>>,
) {
    let sink: MixerDeviceSink = match DeviceSinkBuilder::open_default_sink() {
        Ok(sink) => sink,
        Err(err) => {
            set_phase(&now, Phase::Failed(format!("No audio output: {err}")), None);
            return;
        }
    };
    let mut player: Option<Player> = None;
    let mut current: Option<Station> = None;
    let mut attempt: usize = 0;
    let mut retry_at = None;

    loop {
        let timeout = retry_at
            .map(|at: std::time::Instant| at.saturating_duration_since(std::time::Instant::now()))
            .unwrap_or(Duration::from_millis(600))
            .clamp(Duration::from_millis(50), Duration::from_millis(600));

        match rx.recv_timeout(timeout) {
            Ok(Cmd::Play(station)) => {
                attempt = 0;
                retry_at = None;
                start(&sink, &mut player, &station, volume, &now, &recording, &record_path);
                current = Some(station);
            }
            Ok(Cmd::Pause) => {
                if let Some(p) = &player {
                    p.pause();
                }
                if let Ok(mut state) = now.lock() {
                    if state.phase == Phase::Playing {
                        state.phase = Phase::Paused;
                    }
                }
            }
            Ok(Cmd::Resume) => {
                if let Some(p) = &player {
                    p.play();
                }
                if let Ok(mut state) = now.lock() {
                    if state.phase == Phase::Paused {
                        state.phase = Phase::Playing;
                    }
                }
            }
            Ok(Cmd::Toggle) => {
                if let Some(p) = &player {
                    if p.is_paused() {
                        p.play();
                        if let Ok(mut state) = now.lock() {
                            if state.phase == Phase::Paused {
                                state.phase = Phase::Playing;
                            }
                        }
                    } else {
                        p.pause();
                        if let Ok(mut state) = now.lock() {
                            if state.phase == Phase::Playing {
                                state.phase = Phase::Paused;
                            }
                        }
                    }
                } else if let Some(station) = &current {
                    start(&sink, &mut player, station, volume, &now, &recording, &record_path);
                }
            }
            Ok(Cmd::Stop) => {
                player = None;
                current = None;
                retry_at = None;
                set_phase(&now, Phase::Idle, None);
            }
            Ok(Cmd::Volume(value)) => {
                volume = value.clamp(0.0, 1.0);
                if let Some(p) = &player {
                    p.set_volume(volume);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        // Retry a stream that dropped or never connected.
        if let Some(at) = retry_at {
            if std::time::Instant::now() >= at {
                retry_at = None;
                if let Some(station) = current.clone() {
                    attempt = (attempt + 1).min(BACKOFF.len());
                    start(&sink, &mut player, &station, volume, &now, &recording, &record_path);
                }
            }
        }

        let dropped = match (&player, current.is_some()) {
            (Some(p), true) => p.empty() && !p.is_paused(),
            _ => false,
        };
        let retrying = matches!(now.lock().map(|s| s.phase.clone()), Ok(Phase::Playing));
        if dropped && retrying && retry_at.is_none() {
            if attempt >= BACKOFF.len() {
                set_phase(&now, Phase::Failed("Stream unavailable".into()), None);
                player = None;
            } else {
                attempt += 1;
                set_phase(&now, Phase::Retrying(attempt as u32), None);
                retry_at = Some(std::time::Instant::now() + Duration::from_secs(BACKOFF[attempt - 1]));
            }
        }
    }
}

fn start(
    sink: &MixerDeviceSink,
    player: &mut Option<Player>,
    station: &Station,
    volume: f32,
    now: &Arc<Mutex<Snapshot>>,
    recording: &Arc<AtomicBool>,
    record_path: &Arc<Mutex<Option<String>>>,
) {
    set_phase(now, Phase::Connecting, Some(station.id.clone()));
    let source = match RadioSource::open(
        &station.stream_url,
        &station.name,
        recording.clone(),
        record_path.clone(),
    ) {
        Ok(source) => source,
        Err(err) => {
            set_phase(now, Phase::Failed(err), None);
            return;
        }
    };
    let next = Player::connect_new(&sink.mixer());
    next.set_volume(volume);
    next.append(source);
    next.play();
    *player = Some(next);
    set_phase(now, Phase::Playing, Some(station.id.clone()));
}

/// A plain HTTP body as a Symphonia media source. Radio is a forward-only
/// stream, so seeking reports that it is unsupported.
struct NetSource {
    reader: Box<dyn std::io::Read + Send + Sync>,
}

impl NetSource {
    fn new(reader: Box<dyn std::io::Read + Send + Sync>) -> Self {
        Self { reader }
    }
}

impl std::io::Read for NetSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.reader.read(buf)
    }
}

impl std::io::Seek for NetSource {
    fn seek(&mut self, _pos: std::io::SeekFrom) -> std::io::Result<u64> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "live stream",
        ))
    }
}

impl symphonia::core::io::MediaSource for NetSource {
    fn is_seekable(&self) -> bool {
        false
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

/// A live stream decoded with Symphonia and played through rodio. No seeking:
/// radio has no position. The reader blocks on the network, which is fine for
/// the HTTP streams this app offers.
struct RadioSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    channels: NonZero<u16>,
    sample_rate: NonZero<u32>,
    samples: Vec<f32>,
    cursor: usize,
    ended: bool,
    record: Arc<AtomicBool>,
    record_name: String,
    record_path: Arc<Mutex<Option<String>>>,
    wav: Option<Wav>,
}

impl RadioSource {
    fn open(
        url: &str,
        name: &str,
        record: Arc<AtomicBool>,
        record_path: Arc<Mutex<Option<String>>>,
    ) -> Result<Self, String> {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(10))
            .build();
        let response = agent
            .get(url)
            .set("User-Agent", "Radiyo/1.0")
            .set("Icy-MetaData", "0")
            .call()
            .map_err(|err| format!("Stream unavailable: {err}"))?;
        let stream = MediaSourceStream::new(
            Box::new(NetSource::new(response.into_reader())),
            MediaSourceStreamOptions::default(),
        );
        let probed = symphonia::default::get_probe()
            .format(
                &Hint::new(),
                stream,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|err| format!("Unsupported stream: {err}"))?;
        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|track| track.codec_params.sample_rate.is_some())
            .ok_or_else(|| "Stream has no audio track".to_string())?;
        let track_id = track.id;
        let codec_params = track.codec_params.clone();
        let decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|err| format!("Unsupported audio: {err}"))?;
        let sample_rate = codec_params.sample_rate.unwrap_or(44_100);
        let channels = codec_params.channels.map(|c| c.count() as u16).unwrap_or(2);
        Ok(Self {
            format,
            decoder,
            track_id,
            channels: NonZero::new(channels.max(1)).unwrap(),
            sample_rate: NonZero::new(sample_rate.max(8_000)).unwrap(),
            samples: Vec::new(),
            cursor: 0,
            ended: false,
            record,
            record_name: name.to_string(),
            record_path,
            wav: None,
        })
    }

    /// Decode until at least one sample is ready, or the stream ends.
    fn fill(&mut self) {
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet,
                Err(SymphoniaError::IoError(_)) => {
                    self.ended = true;
                    return;
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.ended = true;
                    return;
                }
                Err(_) => {
                    self.ended = true;
                    return;
                }
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    let mut buffer =
                        SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                    buffer.copy_interleaved_ref(decoded);
                    self.samples.clear();
                    self.samples.extend_from_slice(buffer.samples());
                    self.cursor = 0;
                    if !self.samples.is_empty() {
                        self.sync_recording();
                        return;
                    }
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(_) => continue,
            }
        }
    }
}

impl RadioSource {
    /// Start or stop the WAV file to match the record flag, then write the
    /// buffer that was just decoded.
    fn sync_recording(&mut self) {
        let wanted = self.record.load(Ordering::Relaxed);
        if wanted && self.wav.is_none() {
            let path = crate::storage::recordings_dir().join(format!(
                "{}-{}.wav",
                crate::storage::slug(&self.record_name),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            ));
            if let Some(wav) = Wav::create(&path, self.channels.get(), self.sample_rate.get()) {
                if let Ok(mut current) = self.record_path.lock() {
                    *current = Some(path.display().to_string());
                }
                self.wav = Some(wav);
            }
        } else if !wanted && self.wav.is_some() {
            self.wav = None;
            if let Ok(mut current) = self.record_path.lock() {
                *current = None;
            }
        }
        if let Some(wav) = &mut self.wav {
            wav.write(&self.samples);
        }
    }
}

/// A 16-bit PCM WAV file. The header is written twice: once empty, then again
/// with the real sizes when the file closes.
struct Wav {
    file: std::fs::File,
    data: u32,
    channels: u16,
    rate: u32,
}

impl Wav {
    fn create(path: &PathBuf, channels: u16, rate: u32) -> Option<Self> {
        let mut file = std::fs::File::create(path).ok()?;
        file.write_all(&wav_header(0, channels, rate)).ok()?;
        Some(Self {
            file,
            data: 0,
            channels,
            rate,
        })
    }

    fn write(&mut self, samples: &[f32]) {
        let mut bytes = Vec::with_capacity(samples.len() * 2);
        for sample in samples {
            let value = (sample.clamp(-1.0, 1.0) * 32767.0) as i16;
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        if self.file.write_all(&bytes).is_ok() {
            self.data = self.data.saturating_add(bytes.len() as u32);
        }
    }
}

impl Drop for Wav {
    fn drop(&mut self) {
        let _ = self.file.flush();
        let _ = self.file.seek(SeekFrom::Start(0));
        let _ = self.file.write_all(&wav_header(self.data, self.channels, self.rate));
        let _ = self.file.flush();
    }
}

fn wav_header(data: u32, channels: u16, rate: u32) -> [u8; 44] {
    let bits = 16u16;
    let block = channels * bits / 8;
    let byte_rate = rate * block as u32;
    let mut header = [0u8; 44];
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&(36 + data).to_le_bytes());
    header[8..12].copy_from_slice(b"WAVE");
    header[12..16].copy_from_slice(b"fmt ");
    header[16..20].copy_from_slice(&16u32.to_le_bytes());
    header[20..22].copy_from_slice(&1u16.to_le_bytes());
    header[22..24].copy_from_slice(&channels.to_le_bytes());
    header[24..28].copy_from_slice(&rate.to_le_bytes());
    header[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    header[32..34].copy_from_slice(&block.to_le_bytes());
    header[34..36].copy_from_slice(&bits.to_le_bytes());
    header[36..40].copy_from_slice(b"data");
    header[40..44].copy_from_slice(&data.to_le_bytes());
    header
}

impl Iterator for RadioSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        loop {
            if self.cursor < self.samples.len() {
                let sample = self.samples[self.cursor];
                self.cursor += 1;
                return Some(sample);
            }
            if self.ended {
                return None;
            }
            self.fill();
            if self.ended && self.cursor >= self.samples.len() {
                return None;
            }
        }
    }
}

impl Source for RadioSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> NonZero<u16> {
        self.channels
    }

    fn sample_rate(&self) -> NonZero<u32> {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_file_has_valid_header_and_samples() {
        let dir = std::env::temp_dir().join("radiyo-wav-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test.wav");
        {
            let mut wav = Wav::create(&path, 2, 44_100).expect("create wav");
            wav.write(&[0.0, 0.5, -0.5, 1.0]);
        }
        let bytes = std::fs::read(&path).expect("read wav");
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(bytes.len(), 44 + 8);
        let data = u32::from_le_bytes(bytes[40..44].try_into().unwrap());
        assert_eq!(data, 8);
        let riff = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        assert_eq!(riff, 36 + 8);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn wav_header_is_stereo_16_bit() {
        let header = wav_header(0, 2, 44_100);
        assert_eq!(u16::from_le_bytes(header[22..24].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(header[24..28].try_into().unwrap()), 44_100);
        assert_eq!(u32::from_le_bytes(header[28..32].try_into().unwrap()), 176_400);
        assert_eq!(u16::from_le_bytes(header[34..36].try_into().unwrap()), 16);
    }
}
