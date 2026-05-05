# Velovox

A blazingly fast terminal-based speed reader with integrated Text-to-Speech (TTS) support. Using the RSVP (Rapid Serial Visual Presentation) method, Velovox allows you to read documents word-by-word at high speeds, significantly increasing your reading efficiency.

![Velovox Demo](demo.gif)

## Features

- **RSVP Mode**: Read at speeds up to 2000 WPM.
- **TTS Mode**: Integrated Text-to-Speech using the Piper engine.
- **Multi-format Support**: Read `.epub`, `.pdf`, and `.txt` files directly.
- **Progress Saving**: Automatically remembers your position for every file you read.
- **Modern TUI**: Built with Ratatui for a sleek terminal interface.
- **Seamless Switching**: Switch between visual reading and TTS on the fly.

## Installation

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (latest stable)
- `tar` (for extracting the TTS engine)

### Building from Source

```bash
git clone https://github.com/yourusername/velovox.git
cd velovox
cargo build --release
```

The binary will be located at `target/release/velovox`.

## Usage

```bash
velovox --file <PATH_TO_DOCUMENT> --wpm 300
```

### Options

- `-f, --file <FILE>`: Path to the document you want to read (EPUB, PDF, or TXT).
- `-w, --wpm <WPM>`: Target words per minute for RSVP mode (default: 300).
- `-t, --tts`: Start directly in TTS mode.

## Controls

| Key | Action |
|-----|--------|
| `Space` | Toggle Play/Pause (RSVP) or TTS |
| `v` | Switch between RSVP and TTS mode |
| `Up` | Increase WPM |
| `Down` | Decrease WPM |
| `Left` | Previous word/sentence |
| `Right` | Next word/sentence |
| `q` | Quit and save progress |

## How it Works

Velovox uses a focus-point algorithm to position each word so your eyes don't have to move, minimizing saccades and maximizing comprehension at high speeds. 

For TTS, it automatically downloads the Piper TTS engine and a high-quality voice model (`en_US-lessac-low`) to your local cache directory on the first run.
