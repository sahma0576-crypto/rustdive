use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::io::Cursor;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

pub struct VoiceRecorder {
    recording: Arc<AtomicBool>,
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: Arc<Mutex<u32>>,
    channels: Arc<Mutex<u16>>,
}

impl VoiceRecorder {
    pub fn new() -> Self {
        Self {
            recording: Arc::new(AtomicBool::new(false)),
            samples: Arc::new(Mutex::new(Vec::new())),
            sample_rate: Arc::new(Mutex::new(16000)),
            channels: Arc::new(Mutex::new(1)),
        }
    }

    pub fn is_recording(&self) -> bool {
        self.recording.load(Ordering::SeqCst)
    }

    pub fn start(&self) -> Result<(), String> {
        if self.is_recording() {
            return Ok(());
        }

        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "No microphone found".to_string())?;
        let config = device
            .default_input_config()
            .map_err(|e| format!("Mic config error: {e}"))?;

        let sr = config.sample_rate();
        let ch = config.channels();
        *self.sample_rate.lock().unwrap() = sr;
        *self.channels.lock().unwrap() = ch;
        self.samples.lock().unwrap().clear();

        self.recording.store(true, Ordering::SeqCst);
        let rec_flag = self.recording.clone();
        let samples_buf = self.samples.clone();

        std::thread::spawn(move || {
            let err_fn = |err| eprintln!("[RustDive Mic] Stream error: {err}"); let cb_flag = rec_flag.clone();
            let stream_res = match config.sample_format() {
                cpal::SampleFormat::F32 => device.build_input_stream(
                    config.into(),
                    move |data: &[f32], _: &_| {
                        if cb_flag.load(Ordering::SeqCst) {
                            samples_buf.lock().unwrap().extend_from_slice(data);
                        }
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::I16 => device.build_input_stream(
                    config.into(),
                    move |data: &[i16], _: &_| {
                        if cb_flag.load(Ordering::SeqCst) {
                            let mut out = samples_buf.lock().unwrap();
                            out.extend(data.iter().map(|&s| s as f32 / i16::MAX as f32));
                        }
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::U16 => device.build_input_stream(
                    config.into(),
                    move |data: &[u16], _: &_| {
                        if cb_flag.load(Ordering::SeqCst) {
                            let mut out = samples_buf.lock().unwrap();
                            out.extend(
                                data.iter()
                                    .map(|&s| (s as f32 - 32768.0) / 32768.0),
                            );
                        }
                    },
                    err_fn,
                    None,
                ),
                other => {
                    eprintln!("[RustDive Mic] Unsupported format: {other:?}");
                    return;
                }
            };

            if let Ok(stream) = stream_res {
                if stream.play().is_ok() {
                    while rec_flag.load(Ordering::SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }
                }
            }
        });

        Ok(())
    }

    pub fn stop_and_encode_wav(&self) -> Result<Vec<u8>, String> {
        self.recording.store(false, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(80));

        let raw = std::mem::take(&mut *self.samples.lock().unwrap());
        let sr = *self.sample_rate.lock().unwrap();
        let ch = (*self.channels.lock().unwrap()).max(1) as usize;

        if raw.len() < (sr as usize * ch / 5) {
            return Err("Recording too short".to_string());
        }

        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: sr,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer =
                hound::WavWriter::new(&mut cursor, spec).map_err(|e| format!("WAV error: {e}"))?;
            for frame in raw.chunks(ch) {
                let mono: f32 = frame.iter().sum::<f32>() / frame.len() as f32;
                let sample_i16 = (mono.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                writer
                    .write_sample(sample_i16)
                    .map_err(|e| format!("WAV write: {e}"))?;
            }
            writer.finalize().map_err(|e| format!("WAV finalize: {e}"))?;
        }

        Ok(cursor.into_inner())
    }
}


