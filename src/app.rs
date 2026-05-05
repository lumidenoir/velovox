use std::path::PathBuf;
use crate::tts::TtsEngine;
use unicode_segmentation::UnicodeSegmentation;

#[derive(PartialEq, Debug, Copy, Clone)]
pub enum RunMode {
    Rsvp,
    Tts,
}

pub struct App {
    pub words: Vec<String>,
    pub sentences: Vec<String>,
    pub multipliers: Vec<f64>,
    pub current_index: usize, // word index for RSVP
    pub current_sentence_index: usize, // sentence index for TTS
    pub wpm: u64,
    pub paused: bool,
    pub quit: bool,
    pub file_name: String,
    pub tts_engine: Option<TtsEngine>,
    pub mode: RunMode,
}

impl App {
    pub fn new(content: String, wpm: u64, file_name: String, model_path: PathBuf, config_path: PathBuf, piper_bin: PathBuf, mode: RunMode) -> Self {
        let preprocessed = Self::preprocess_text(&content);
        
        let words: Vec<String> = preprocessed
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
            
        let sentences: Vec<String> = preprocessed
            .unicode_sentences()
            .map(|s| s.to_string())
            .collect();

        let multipliers = words.iter().map(|word| {
            let mut m = 1.0;
            if word.ends_with('.') || word.ends_with('!') || word.ends_with('?') {
                m = 2.0;
            } else if word.ends_with(',') || word.ends_with(';') || word.ends_with(':') {
                m = 1.5;
            }
            if word.len() > 8 {
                m *= 1.2;
            }
            m
        }).collect();

        let tts_engine = Some(TtsEngine::new(model_path, config_path, piper_bin));

        Self {
            words,
            sentences,
            multipliers,
            current_index: 0,
            current_sentence_index: 0,
            wpm,
            paused: true,
            quit: false,
            file_name,
            tts_engine,
            mode,
        }
    }

    fn preprocess_text(text: &str) -> String {
        let mut result = String::new();
        let mut last_was_empty = false;
        
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                if !last_was_empty {
                    result.push_str("\n\n");
                }
                last_was_empty = true;
            } else {
                if !result.is_empty() && !last_was_empty {
                    result.push(' ');
                }
                result.push_str(trimmed);
                last_was_empty = false;
            }
        }
        result
    }

    pub fn current_word(&self) -> Option<&String> {
        self.words.get(self.current_index)
    }

    pub fn current_sentence(&self) -> Option<&String> {
        self.sentences.get(self.current_sentence_index)
    }

    pub fn next_sentence(&self) -> Option<&String> {
        self.sentences.get(self.current_sentence_index + 1)
    }

    pub fn next(&mut self) {
        match self.mode {
            RunMode::Rsvp => {
                if self.current_index < self.words.len() - 1 {
                    self.current_index += 1;
                } else {
                    self.paused = true;
                }
            }
            RunMode::Tts => {
                if self.current_sentence_index < self.sentences.len() - 1 {
                    self.current_sentence_index += 1;
                    self.speak_current_sentence(false);
                    self.prefetch_upcoming_sentences();
                } else {
                    self.paused = true;
                }
            }
        }
    }

    pub fn prev(&mut self) {
        match self.mode {
            RunMode::Rsvp => {
                if self.current_index > 0 {
                    self.current_index -= 1;
                }
            }
            RunMode::Tts => {
                if self.current_sentence_index > 0 {
                    self.current_sentence_index -= 1;
                    self.speak_current_sentence(false);
                    self.prefetch_upcoming_sentences();
                }
            }
        }
    }

    pub fn delay_ms(&self) -> u64 {
        let base_delay = 60_000 / self.wpm;
        let m = self.multipliers.get(self.current_index).copied().unwrap_or(1.0);
        (base_delay as f64 * m) as u64
    }

    pub fn time_remaining_ms(&self) -> u64 {
        if self.mode == RunMode::Rsvp {
            if self.current_index >= self.multipliers.len() { return 0; }
            let base_delay = 60_000 / self.wpm;
            let remaining_sum: f64 = self.multipliers[self.current_index..].iter().sum();
            (base_delay as f64 * remaining_sum) as u64
        } else {
            (self.sentences.len().saturating_sub(self.current_sentence_index) as u64) * 3000
        }
    }

    pub fn calculate_orp(word: &str) -> usize {
        let letters: String = word.chars().filter(|c| c.is_alphabetic()).collect();
        let len = letters.len();
        if len == 0 { return 0; }
        let focus_index = match len {
            1..=3 => 0,
            4..=5 => 1,
            6..=9 => 2,
            10..=12 => 3,
            _ => ( (len as f64 - 1.0).log2().floor() as usize ) + 1,
        };
        let mut alpha_count = 0;
        for (i, c) in word.char_indices() {
            if c.is_alphabetic() {
                if alpha_count == focus_index { return i; }
                alpha_count += 1;
            }
        }
        0
    }

    pub fn speak_current_sentence(&mut self, append: bool) {
        if self.mode == RunMode::Tts {
            if let (Some(sentence), Some(tts)) = (self.current_sentence(), &self.tts_engine) {
                tts.speak(sentence, append);
            }
        }
    }

    pub fn prefetch_upcoming_sentences(&self) {
        if let Some(tts) = &self.tts_engine {
            let start = self.current_sentence_index + 1;
            let end = (start + 5).min(self.sentences.len());
            if start < end {
                let upcoming = self.sentences[start..end].to_vec();
                tts.prefetch(upcoming);
            }
        }
    }

    pub fn toggle_tts(&mut self) {
        if self.mode == RunMode::Tts {
            self.paused = !self.paused;
            if !self.paused {
                if let Some(tts) = &self.tts_engine {
                    tts.refresh_output();
                }
                self.speak_current_sentence(false);
                self.prefetch_upcoming_sentences();
            } else {
                if let Some(tts) = &self.tts_engine {
                    tts.stop();
                }
            }
        }
    }
    
    pub fn is_audio_finished(&self) -> bool {
        if let Some(tts) = &self.tts_engine {
            tts.is_finished()
        } else {
            true
        }
    }

    pub fn sync_sentence_to_word(&mut self) {
        let mut word_count = 0;
        for (i, sentence) in self.sentences.iter().enumerate() {
            let sentence_words = sentence.split_whitespace().count();
            if word_count + sentence_words > self.current_index {
                self.current_sentence_index = i;
                return;
            }
            word_count += sentence_words;
        }
        self.current_sentence_index = self.sentences.len().saturating_sub(1);
    }

    pub fn sync_word_to_sentence(&mut self) {
        let mut word_count = 0;
        for i in 0..self.current_sentence_index {
            word_count += self.sentences[i].split_whitespace().count();
        }
        self.current_index = word_count;
    }
}
