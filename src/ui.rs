use crate::app::{App, RunMode};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, Paragraph, Wrap},
};

pub fn ui(f: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Header
            Constraint::Min(1),    // Main Display
            Constraint::Length(3), // Progress Bar
            Constraint::Length(1), // Footer
        ])
        .split(f.size());

    // --- Header ---
    let time_left_ms = app.time_remaining_ms();
    let seconds = (time_left_ms / 1000) % 60;
    let minutes = (time_left_ms / (1000 * 60)) % 60;
    let hours = time_left_ms / (1000 * 60 * 60);

    let time_str = if hours > 0 {
        format!("{:02}h {:02}m {:02}s", hours, minutes, seconds)
    } else if minutes > 0 {
        format!("{:02}m {:02}s", minutes, seconds)
    } else {
        format!("{:02}s", seconds)
    };

    let progress_text = if app.mode == RunMode::Rsvp {
        format!(" {}/{} words ", app.current_index + 1, app.words.len())
    } else {
        format!(" {}/{} sentences ", app.current_sentence_index + 1, app.sentences.len())
    };

    let header_content = Line::from(vec![
        Span::styled(
            format!(" Mode: {:?} ", app.mode),
            Style::default().fg(Color::Yellow),
        ),
        Span::raw(" | "),
        Span::styled(
            format!(" Time: {} ", time_str),
            Style::default().fg(Color::Magenta),
        ),
        Span::raw(" | "),
        Span::styled(
            format!(" WPM: {} ", app.wpm),
            Style::default().fg(Color::Cyan),
        ),
        Span::raw(" | "),
        Span::styled(
            progress_text,
            Style::default().fg(Color::Green),
        ),
    ]);

    let header = Paragraph::new(header_content)
        .alignment(Alignment::Left)
        .block(Block::default().borders(Borders::NONE));
    f.render_widget(header, chunks[0]);

    // --- Main Display ---
    match app.mode {
        RunMode::Rsvp => {
            if let Some(word) = app.current_word() {
                let orp_index = App::calculate_orp(word);
                let before = &word[..orp_index];
                let pivot = &word[orp_index..orp_index + 1];
                let after = &word[orp_index + 1..];

                let mut spans = Vec::new();
                spans.push(Span::raw(before));
                spans.push(Span::styled(
                    pivot,
                    Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
                ));
                spans.push(Span::raw(after));

                let prefix_len = before.chars().count();
                let screen_center = chunks[1].width / 2;
                let left_padding = screen_center.saturating_sub(prefix_len as u16);

                let mut final_spans = vec![Span::raw(" ".repeat(left_padding as usize))];
                final_spans.extend(spans);

                let rsvp_paragraph = Paragraph::new(Line::from(final_spans))
                    .alignment(Alignment::Left)
                    .block(Block::default().borders(Borders::NONE));

                let vertical_center = chunks[1].height / 2;
                let rsvp_area = Rect::new(chunks[1].x, chunks[1].y + vertical_center, chunks[1].width, 1);
                f.render_widget(rsvp_paragraph, rsvp_area);

                // Focus lines
                let top_focus_area = Rect::new(chunks[1].x, chunks[1].y + vertical_center - 1, chunks[1].width, 1);
                f.render_widget(Paragraph::new("|").alignment(Alignment::Center), top_focus_area);
                let bottom_focus_area = Rect::new(chunks[1].x, chunks[1].y + vertical_center + 1, chunks[1].width, 1);
                f.render_widget(Paragraph::new("|").alignment(Alignment::Center), bottom_focus_area);
            }
        }
        RunMode::Tts => {
            let current = app.current_sentence().cloned().unwrap_or_default();
            let next = app.next_sentence().cloned().unwrap_or_default();

            let lines = vec![
                Line::from(""), // Top padding
                Line::from(Span::styled(
                    current,
                    Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
                )),
                Line::from(""), // Spacer
                Line::from(Span::styled(
                    format!("(Next) {}", next),
                    Style::default().fg(Color::DarkGray),
                )),
            ];

            let para = Paragraph::new(lines)
                .alignment(Alignment::Center)
                .wrap(Wrap { trim: true });

            let vertical_layout = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Percentage(30),
                    Constraint::Min(1),
                    Constraint::Percentage(30),
                ])
                .split(chunks[1]);
            
            f.render_widget(para, vertical_layout[1]);
        }
    }

    // --- Progress Bar ---
    let progress = if app.mode == RunMode::Rsvp {
        if app.words.is_empty() { 0.0 } else { app.current_index as f64 / app.words.len() as f64 }
    } else {
        if app.sentences.is_empty() { 0.0 } else { app.current_sentence_index as f64 / app.sentences.len() as f64 }
    };

    let gauge = Gauge::default()
        .block(Block::default().borders(Borders::ALL).title("Progress"))
        .gauge_style(Style::default().fg(Color::Cyan))
        .ratio(progress);
    f.render_widget(gauge, chunks[2]);

    // --- Footer ---
    let status = if app.mode == RunMode::Rsvp {
        format!(" [Space]: {} | [V]: Toggle Mode | [Arrows]: Adj.WPM / Scroll | [Q]: Quit", 
            if app.paused { "Resume" } else { "Pause" })
    } else {
        format!(" [Space]: {} | [V]: Toggle Mode | [Arrows]: Next/Prev Sentence | [Q]: Quit",
            if app.paused { "Start TTS" } else { "Stop TTS" })
    };
    let footer = Paragraph::new(status).style(Style::default().fg(Color::DarkGray));
    f.render_widget(footer, chunks[3]);
}
