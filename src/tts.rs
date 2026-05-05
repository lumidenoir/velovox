use std::io::{Write, Read};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use std::thread;
use rodio::{OutputStream, Sink, buffer::SamplesBuffer};
use cpal::traits::{HostTrait, DeviceTrait};
use std::path::PathBuf;

pub struct TtsEngine {
    model_path: PathBuf,
    config_path: PathBuf,
    piper_bin: PathBuf,
    cache: Arc<Mutex<HashMap<String, Vec<i16>>>>,
    sink: Arc<Mutex<Sink>>,
    _stream: Arc<Mutex<Option<OutputStream>>>,
    sample_rate: u32,
    busy: Arc<Mutex<bool>>,
}

impl TtsEngine {
    pub fn new(model_path: PathBuf, config_path: PathBuf, piper_bin: PathBuf) -> Self {
        let device = Self::find_default_device();
        let (stream, handle) = if let Some(d) = device {
             OutputStream::try_from_device(&d).expect("Failed to open audio output from device")
        } else {
             OutputStream::try_default().expect("Failed to open default audio output")
        };
        
        let sink = Sink::try_new(&handle).expect("Failed to create sink");
        
        let sample_rate = Self::read_sample_rate(&config_path).unwrap_or(22050);

        Self {
            model_path,
            config_path,
            piper_bin,
            cache: Arc::new(Mutex::new(HashMap::new())),
            sink: Arc::new(Mutex::new(sink)),
            _stream: Arc::new(Mutex::new(Some(stream))),
            sample_rate,
            busy: Arc::new(Mutex::new(false)),
        }
    }

    fn find_default_device() -> Option<cpal::Device> {
        let host = cpal::default_host();
        // Specifically look for a device named "default" which PipeWire/PulseAudio usually provide
        if let Ok(devices) = host.output_devices() {
            for device in devices {
                if let Ok(name) = device.name() {
                    if name == "default" || name.to_lowercase().contains("pipewire") || name.to_lowercase().contains("pulse") {
                        return Some(device);
                    }
                }
            }
        }
        host.default_output_device()
    }

    pub fn refresh_output(&self) {
        let device = Self::find_default_device();
        let result = if let Some(d) = device {
            OutputStream::try_from_device(&d).ok()
        } else {
            OutputStream::try_default().ok()
        };

        if let Some((stream, handle)) = result {
            if let Ok(new_sink) = Sink::try_new(&handle) {
                let mut stream_lock = self._stream.lock().unwrap();
                *stream_lock = Some(stream);
                let mut sink_lock = self.sink.lock().unwrap();
                *sink_lock = new_sink;
            }
        }
    }

    pub fn speak(&self, text: &str, append: bool) {
        let sink_clone = Arc::clone(&self.sink);
        if !append {
            sink_clone.lock().unwrap().stop();
        }
        
        let mut busy = self.busy.lock().unwrap();
        *busy = true;

        let cache = self.cache.lock().unwrap();
        if let Some(samples) = cache.get(text) {
            let source = SamplesBuffer::new(1, self.sample_rate, samples.clone());
            sink_clone.lock().unwrap().append(source);
            sink_clone.lock().unwrap().play();
            *busy = false;
        } else {
            let text = text.to_string();
            let model_path = self.model_path.clone();
            let config_path = self.config_path.clone();
            let piper_bin = self.piper_bin.clone();
            let busy_clone = Arc::clone(&self.busy);
            let sample_rate = self.sample_rate;
            
            thread::spawn(move || {
                if let Ok(samples) = Self::synthesize_text(&text, &model_path, &config_path, &piper_bin) {
                    let s = sink_clone.lock().unwrap();
                    let source = SamplesBuffer::new(1, sample_rate, samples);
                    s.append(source);
                    s.play();
                }
                let mut b = busy_clone.lock().unwrap();
                *b = false;
            });
        }
    }

    pub fn prefetch(&self, pieces: Vec<String>) {
        let cache = Arc::clone(&self.cache);
        let model_path = self.model_path.clone();
        let config_path = self.config_path.clone();
        let piper_bin = self.piper_bin.clone();

        thread::spawn(move || {
            for text in pieces {
                {
                    let c = cache.lock().unwrap();
                    if c.contains_key(&text) {
                        continue;
                    }
                }

                if let Ok(samples) = Self::synthesize_text(&text, &model_path, &config_path, &piper_bin) {
                    let mut c = cache.lock().unwrap();
                    c.insert(text, samples);
                }
            }
        });
    }

    pub fn stop(&self) {
        let sink = self.sink.lock().unwrap();
        sink.stop();
        let mut b = self.busy.lock().unwrap();
        *b = false;
    }

    pub fn is_finished(&self) -> bool {
        let busy = self.busy.lock().unwrap();
        let sink = self.sink.lock().unwrap();
        !*busy && sink.empty()
    }

    fn synthesize_text(text: &str, model_path: &PathBuf, config_path: &PathBuf, piper_bin: &PathBuf) -> Result<Vec<i16>, Box<dyn std::error::Error>> {
        let mut child = Command::new(piper_bin)
            .arg("--model").arg(model_path)
            .arg("--config").arg(config_path)
            .arg("--output-raw")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        if let Some(mut stdin) = child.stdin.take() {
            writeln!(stdin, "{}", text)?;
            drop(stdin);
        }

        let mut audio_data = Vec::new();
        if let Some(mut stdout) = child.stdout.take() {
            stdout.read_to_end(&mut audio_data)?;
        }

        child.wait()?;

        let samples: Vec<i16> = audio_data
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
            
        Ok(samples)
    }

    fn read_sample_rate(config_path: &PathBuf) -> Option<u32> {
        let content = std::fs::read_to_string(config_path).ok()?;
        let json: serde_json::Value = serde_json::from_str(&content).ok()?;
        json["audio"]["sample_rate"].as_u64().map(|s| s as u32)
    }
}
