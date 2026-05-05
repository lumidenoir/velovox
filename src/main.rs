use clap::Parser;
use crossterm::{
    event::{self, Event, KeyCode},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend};
use std::{
    io,
    path::Path,
    time::{Duration, Instant},
};

mod app;
mod ui;
mod tts;

use crate::app::{App, RunMode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;

#[derive(Serialize, Deserialize, Default)]
struct ProgressState {
    positions: HashMap<String, usize>,
}

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// File to read
    #[arg(short, long)]
    file: String,

    /// Words per minute
    #[arg(short, long, default_value_t = 300)]
    wpm: u64,

    /// Start in TTS mode
    #[arg(short, long)]
    tts: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    let content = load_file_content(&args.file)?;
    
    // Download piper model if needed
    let model_paths = download_piper_model()?;
    
    let mode = if args.tts { RunMode::Tts } else { RunMode::Rsvp };
    
    let mut app = App::new(content, args.wpm, args.file.clone(), model_paths.0, model_paths.1, model_paths.2, mode);

    // Restore progress
    let mut state = load_state();
    let file_key = fs::canonicalize(&args.file)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| args.file.clone());

    if let Some(&pos) = state.positions.get(&file_key) {
        app.current_index = pos.min(app.words.len().saturating_sub(1));
        if mode == RunMode::Tts {
            app.sync_sentence_to_word();
        }
    }

    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut last_tick = Instant::now();
    let tick_rate = Duration::from_millis(50);

    loop {
        terminal.draw(|f| ui::ui(f, &app))?;

        let timeout = tick_rate
            .checked_sub(last_tick.elapsed())
            .unwrap_or(Duration::from_secs(0));

        if event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') => {
                        app.quit = true;
                    }
                    KeyCode::Char(' ') => {
                        if app.mode == RunMode::Tts {
                            app.toggle_tts();
                        } else {
                            app.paused = !app.paused;
                        }
                    }
                    KeyCode::Char('v') => {
                        match app.mode {
                            RunMode::Rsvp => {
                                app.mode = RunMode::Tts;
                                app.sync_sentence_to_word();
                                app.paused = true;
                            }
                            RunMode::Tts => {
                                if let Some(tts) = &app.tts_engine {
                                    tts.stop();
                                }
                                app.mode = RunMode::Rsvp;
                                app.sync_word_to_sentence();
                                app.paused = true;
                            }
                        }
                    }
                    KeyCode::Up => {
                        app.wpm = (app.wpm + 10).min(2000);
                    }
                    KeyCode::Down => {
                        app.wpm = app.wpm.saturating_sub(10).max(50);
                    }
                    KeyCode::Left => {
                        app.prev();
                    }
                    KeyCode::Right => {
                        app.next();
                    }
                    _ => {}
                }
            }
        }

        if app.quit {
            break;
        }

        if app.mode == RunMode::Rsvp {
            if !app.paused && last_tick.elapsed() >= Duration::from_millis(app.delay_ms()) {
                app.next();
                last_tick = Instant::now();
            }
        } else {
            if !app.paused && app.is_audio_finished() {
                app.next();
                if app.current_sentence_index >= app.sentences.len() - 1 {
                    app.paused = true;
                }
            }
        }

        if app.mode == RunMode::Rsvp && app.current_index >= app.words.len() - 1 && !app.paused {
            app.paused = true;
        }
    }

    if app.mode == RunMode::Tts {
        app.sync_word_to_sentence();
    }
    state.positions.insert(file_key.clone(), app.current_index);
    save_state(&state);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen,)?;
    terminal.show_cursor()?;

    Ok(())
}

fn load_file_content(path: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path_buf = Path::new(path);
    let extension = path_buf.extension().and_then(|s| s.to_str()).unwrap_or("");
    match extension.to_lowercase().as_str() {
        "epub" => {
            let mut doc = epub::doc::EpubDoc::new(path)?;
            let mut full_text = String::new();
            let count = doc.get_num_chapters();
            for i in 0..count {
                doc.set_current_chapter(i);
                if let Some((content, _)) = doc.get_current_str() {
                    let text = html2text::from_read(content.as_bytes(), 80).unwrap_or_default();
                    full_text.push_str(&text);
                    full_text.push('\n');
                }
            }
            Ok(full_text)
        }
        "pdf" => {
            let text = pdf_extract::extract_text(path)?;
            Ok(text)
        }
        _ => Ok(std::fs::read_to_string(path)?),
    }
}

fn get_state_path() -> Option<std::path::PathBuf> {
    dirs::cache_dir().map(|mut p| {
        p.push("velovox_state.json");
        p
    })
}

fn load_state() -> ProgressState {
    if let Some(path) = get_state_path() {
        if let Ok(content) = fs::read_to_string(path) {
            return serde_json::from_str(&content).unwrap_or_default();
        }
    }
    ProgressState::default()
}

fn save_state(state: &ProgressState) {
    if let Some(path) = get_state_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let _ = fs::write(path, json);
        }
    }
}

fn download_piper_model() -> Result<(std::path::PathBuf, std::path::PathBuf, std::path::PathBuf), Box<dyn std::error::Error>> {
    let mut cache_dir = dirs::cache_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
    cache_dir.push("velovox_piper");
    fs::create_dir_all(&cache_dir)?;

    let onnx_path = cache_dir.join("en_US-lessac-low.onnx");
    let json_path = cache_dir.join("en_US-lessac-low.onnx.json");
    let piper_bin = cache_dir.join("piper").join("piper");

    let onnx_url = "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/lessac/low/en_US-lessac-low.onnx";
    let json_url = "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/lessac/low/en_US-lessac-low.onnx.json";
    let piper_bin_url = "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_linux_x86_64.tar.gz";

    if !piper_bin.exists() {
        println!("Downloading Piper TTS binary...");
        let tarball_path = cache_dir.join("piper.tar.gz");
        let mut response = reqwest::blocking::get(piper_bin_url)?;
        let mut file = fs::File::create(&tarball_path)?;
        io::copy(&mut response, &mut file)?;
        std::process::Command::new("tar")
            .arg("-xzf")
            .arg(&tarball_path)
            .current_dir(&cache_dir)
            .status()?;
    }

    if !onnx_path.exists() {
        println!("Downloading Piper TTS model (this happens once)...");
        let mut response = reqwest::blocking::get(onnx_url)?;
        let mut file = fs::File::create(&onnx_path)?;
        io::copy(&mut response, &mut file)?;
    }

    if !json_path.exists() {
        println!("Downloading Piper TTS config...");
        let mut response = reqwest::blocking::get(json_url)?;
        let mut file = fs::File::create(&json_path)?;
        io::copy(&mut response, &mut file)?;
    }
    
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(metadata) = fs::metadata(&piper_bin) {
            let mut perms = metadata.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&piper_bin, perms);
        }
    }

    Ok((onnx_path, json_path, piper_bin))
}
