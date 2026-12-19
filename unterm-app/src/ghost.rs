//! Predictive command text at the terminal cursor.
//!
//! The predictor itself lives in `unterm-services`; this module is the small
//! GUI bridge that translates winit keys and keeps an overlay inside its pane.

use termwiz::cell::unicode_column_width;
use unterm_services::ghost_text::InputEvent;
use winit::keyboard::{Key, NamedKey};

/// Warm up the predictor on a background thread: load shell/persisted command
/// history first so fresh panes immediately complete recent commands, then
/// merge the signed on-disk manifest flag catalog.
pub fn warm_up() {
    ensure_manifest_flags_loading();
}

/// Merge shell command history and the signed on-disk manifest flag catalog
/// once, off the key-event path. Built-in completions remain immediately
/// available while this worker is running; shell history and manifest-only
/// agents become available as soon as it finishes.
fn ensure_manifest_flags_loading() {
    use std::sync::OnceLock;
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        std::thread::Builder::new()
            .name("ghost-manifest-flags".to_string())
            .spawn(|| {
                unterm_services::ghost_text::ensure_history_loaded();
                let Ok(set) = unterm_agents::fetch_manifests_offline() else {
                    return;
                };
                for manifest in set.for_current_platform() {
                    let args: Vec<String> = manifest
                        .launch
                        .flag_catalog
                        .iter()
                        .map(|flag| flag.arg.clone())
                        .collect();
                    unterm_services::ghost_text::merge_manifest_flags(&manifest.launch.exec, &args);
                }
            })
            .ok();
    });
}

/// Whether keys typed into `pane_id` are a command line worth predicting.
///
/// Not while an agent owns the pane. The predictor only sees keystrokes, so
/// inside Claude Code's prompt box it recorded every prompt as a "command",
/// shared it with every other tab, and drew it at the cursor as grey text --
/// on top of the agent's own suggestion, and sometimes a prompt from another
/// tab. It read as the agent suggesting something it never saw. The agent has
/// its own completion; ours is for the shell.
///
/// From what the status bar already knows about the pane (the foreground
/// process, matched against the agent manifests), so a keystroke never waits
/// on the process table.
pub fn pane_takes_predictions(pane_id: u64) -> bool {
    let facts = crate::statsbar::known_facts(pane_id as usize);
    if facts.agent_id.is_some() {
        return false;
    }
    let title = facts.title.to_ascii_lowercase();
    let proc = facts.process.to_ascii_lowercase();
    if title.contains("agy")
        || title.contains("antigravity")
        || proc.contains("agy")
        || proc.contains("antigravity")
    {
        return false;
    }
    true
}

/// Feed a key that reached the PTY to the predictor.
///
/// Returns true when the overlay may have changed and therefore needs a frame.
pub fn observe_key(pane_id: u64, key: &Key, ctrl: bool, alt: bool) -> bool {
    if !pane_takes_predictions(pane_id) {
        // Nothing typed here is kept, and nothing half-typed before the
        // agent started is left hanging at its prompt.
        unterm_services::ghost_text::cancel_input(pane_id);
        return false;
    }
    ensure_manifest_flags_loading();
    match effect_for(key, ctrl, alt) {
        Effect::Events(events) => {
            for event in events {
                unterm_services::ghost_text::observe(pane_id, event, &[]);
            }
            true
        }
        Effect::Cancel => {
            unterm_services::ghost_text::cancel_input(pane_id);
            true
        }
        Effect::Ignore => false,
    }
}

/// Feed text committed by an input method to the predictor.
pub fn observe_text(pane_id: u64, text: &str) -> bool {
    if !pane_takes_predictions(pane_id) {
        unterm_services::ghost_text::cancel_input(pane_id);
        return false;
    }
    ensure_manifest_flags_loading();
    let mut changed = false;
    for ch in text.chars().filter(|ch| !ch.is_control()) {
        unterm_services::ghost_text::observe(pane_id, InputEvent::Char(ch), &[]);
        changed = true;
    }
    changed
}

/// Feed pasted text to the predictor so single-line pastes (such as pasting a
/// flag or path after a command name) keep the current input buffer in sync
/// and commit the complete command on Enter.
pub fn observe_paste(pane_id: u64, text: &str) -> bool {
    if !pane_takes_predictions(pane_id) {
        unterm_services::ghost_text::cancel_input(pane_id);
        return false;
    }
    ensure_manifest_flags_loading();
    if text.contains('\n') || text.contains('\r') {
        unterm_services::ghost_text::cancel_input(pane_id);
        return true;
    }
    observe_text(pane_id, text)
}

/// Right Arrow and End accept a visible prediction, as in the previous GUI.
pub fn is_accept_key(key: &Key, ctrl: bool, shift: bool, alt: bool) -> bool {
    if ctrl || shift || alt {
        return false;
    }
    matches!(key, Key::Named(NamedKey::ArrowRight | NamedKey::End))
}

/// Keep the overlay within the focused pane, measuring terminal columns rather
/// than Unicode scalar values so CJK and emoji do not spill into a neighbour.
/// Whether the cells a prediction would cover are empty.
///
/// The prediction is drawn over the grid with no background of its own, so
/// anything already in those cells shows through it. Usually that is the
/// shell's own prediction: PSReadLine (on by default in PowerShell 7), fish
/// and zsh-autosuggestions draw theirs in exactly the same place, and since
/// ours is preloaded from the same shell history they often suggest the very
/// same text -- two greys a fraction apart, which reads as a double image.
/// When the shell is already showing something there, it wins.
pub fn cells_are_free(cells: &[unterm_engine::StyledCell], from: usize, columns: usize) -> bool {
    cells
        .iter()
        .skip(from)
        .take(columns)
        .all(|cell| cell.ch == ' ' || cell.ch == '\0')
}

/// Whether the screen has caught up with the keys the prediction is for: the
/// text just before the cursor ends with what the predictor thinks is typed.
///
/// The predictor hears a key the moment it is pressed; the shell echoes it a
/// few milliseconds later. Drawn in between, the prediction for `c` lands at
/// the cursor that has not moved yet -- `laude --dangerously-skip-...` where
/// `claude` should be -- and typing fast strings those frames together into
/// grey text with letters doubled or missing. The same check keeps a
/// prediction off a line the predictor has lost track of (edited by a
/// completion menu, recalled from history, rewritten by the shell).
pub fn echo_matches(cells: &[unterm_engine::StyledCell], cursor_x: usize, input: &str) -> bool {
    if input.is_empty() {
        return false;
    }
    let before: String = cells
        .iter()
        .take(cursor_x)
        .filter(|cell| cell.width > 0)
        .map(|cell| if cell.ch == '\0' { ' ' } else { cell.ch })
        .collect();
    if before.ends_with(input) {
        return true;
    }
    // A command longer than what is left of the row wrapped onto it: what
    // the row holds must then be the end of the command.
    !before.is_empty() && input.chars().count() > before.chars().count() && input.ends_with(&before)
}

pub fn truncate_to_columns(text: &str, max_columns: usize) -> String {
    let mut used = 0usize;
    text.chars()
        .take_while(|ch| {
            let width = column_width(*ch);
            if used.saturating_add(width) > max_columns {
                return false;
            }
            used += width;
            true
        })
        .collect()
}

/// A theme-derived muted foreground remains legible in both light and dark
/// themes while still reading as a prediction rather than committed output.
pub fn color(foreground: [f32; 4], background: [f32; 4]) -> [f32; 4] {
    const FOREGROUND_SHARE: f32 = 0.48;
    [
        background[0] + (foreground[0] - background[0]) * FOREGROUND_SHARE,
        background[1] + (foreground[1] - background[1]) * FOREGROUND_SHARE,
        background[2] + (foreground[2] - background[2]) * FOREGROUND_SHARE,
        1.0,
    ]
}

enum Effect {
    Events(Vec<InputEvent>),
    Cancel,
    Ignore,
}

fn effect_for(key: &Key, ctrl: bool, alt: bool) -> Effect {
    match key {
        Key::Character(text) if ctrl => {
            let Some(ch) = text.chars().next().map(|ch| ch.to_ascii_lowercase()) else {
                return Effect::Ignore;
            };
            match ch {
                'c' | 'g' => Effect::Events(vec![InputEvent::Cancel]),
                'u' | 'w' => Effect::Events(vec![InputEvent::ClearLine]),
                _ => Effect::Ignore,
            }
        }
        Key::Character(_) if alt => Effect::Ignore,
        Key::Character(text) => {
            let events = text
                .chars()
                .filter(|ch| !ch.is_control())
                .map(InputEvent::Char)
                .collect::<Vec<_>>();
            if events.is_empty() {
                Effect::Ignore
            } else {
                Effect::Events(events)
            }
        }
        Key::Named(NamedKey::Space) if !ctrl && !alt => Effect::Events(vec![InputEvent::Char(' ')]),
        Key::Named(NamedKey::Enter) => Effect::Events(vec![InputEvent::Enter]),
        Key::Named(NamedKey::Backspace) => Effect::Events(vec![InputEvent::Backspace]),
        Key::Named(NamedKey::Escape | NamedKey::Cancel) => Effect::Events(vec![InputEvent::Cancel]),
        // These keys let the shell rewrite or reposition within the line.
        // Since the GUI cannot see the resulting readline buffer, discard its
        // heuristic copy rather than draw a prediction at the wrong position.
        Key::Named(
            NamedKey::ArrowUp
            | NamedKey::ArrowDown
            | NamedKey::ArrowLeft
            | NamedKey::ArrowRight
            | NamedKey::Home
            | NamedKey::End
            | NamedKey::Tab
            | NamedKey::Delete,
        ) => Effect::Cancel,
        _ => Effect::Ignore,
    }
}

fn column_width(ch: char) -> usize {
    let mut encoded = [0u8; 4];
    unicode_column_width(ch.encode_utf8(&mut encoded), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn character(text: &str) -> Key {
        Key::Character(text.into())
    }

    fn named(key: NamedKey) -> Key {
        Key::Named(key)
    }

    #[test]
    fn plain_text_reaches_the_predictor() {
        let pane = 910_001;
        unterm_services::ghost_text::forget(pane);
        assert!(observe_key(pane, &character("cod"), false, false));
        let snapshot = unterm_services::ghost_text::debug_snapshot(pane).unwrap();
        assert_eq!(snapshot.input_buffer, "cod");
        assert_eq!(snapshot.ghost.as_deref(), Some("ex"));
        unterm_services::ghost_text::forget(pane);
    }

    #[test]
    fn control_editing_has_the_same_meaning_as_readline() {
        let pane = 910_002;
        unterm_services::ghost_text::forget(pane);
        observe_key(pane, &character("abc"), false, false);
        observe_key(pane, &character("w"), true, false);
        assert_eq!(
            unterm_services::ghost_text::debug_snapshot(pane)
                .unwrap()
                .input_buffer,
            ""
        );
        unterm_services::ghost_text::forget(pane);
    }

    #[test]
    fn navigation_invalidates_the_heuristic_line() {
        let pane = 910_003;
        unterm_services::ghost_text::forget(pane);
        observe_key(pane, &character("cod"), false, false);
        observe_key(pane, &named(NamedKey::ArrowLeft), false, false);
        assert_eq!(
            unterm_services::ghost_text::debug_snapshot(pane)
                .unwrap()
                .input_buffer,
            ""
        );
        unterm_services::ghost_text::forget(pane);
    }

    #[test]
    fn only_plain_right_and_end_accept() {
        assert!(is_accept_key(
            &named(NamedKey::ArrowRight),
            false,
            false,
            false
        ));
        assert!(is_accept_key(&named(NamedKey::End), false, false, false));
        assert!(!is_accept_key(
            &named(NamedKey::ArrowRight),
            true,
            false,
            false
        ));
        assert!(!is_accept_key(
            &named(NamedKey::ArrowLeft),
            false,
            false,
            false
        ));
    }

    fn cells(text: &str) -> Vec<unterm_engine::StyledCell> {
        text.chars()
            .map(|ch| unterm_engine::StyledCell::new(ch, Default::default(), 1))
            .collect()
    }

    #[test]
    fn a_prediction_gives_way_to_what_the_shell_already_shows() {
        // `PS> git st` with PSReadLine's own grey `atus` after the cursor.
        let line = cells("PS> git status      ");
        assert!(!cells_are_free(&line, 10, 4), "the shell's prediction is there");
        // Nothing after the cursor: ours may draw.
        let line = cells("PS> git st          ");
        assert!(cells_are_free(&line, 10, 4));
        // A row shorter than the prediction counts its missing cells as empty.
        assert!(cells_are_free(&cells("PS> git st"), 10, 4));
    }

    #[test]
    fn a_prediction_waits_for_the_shell_to_echo_the_key() {
        // `c` pressed, not echoed yet: the cursor still sits after the prompt.
        let line = cells("PS> ");
        assert!(!echo_matches(&line, 4, "c"));
        // Echoed: now the prediction belongs at the cursor.
        let line = cells("PS> c");
        assert!(echo_matches(&line, 5, "c"));
        assert!(echo_matches(&cells("PS> claude "), 11, "claude "));
        // The predictor lost track of the line: nothing is drawn.
        assert!(!echo_matches(&cells("PS> git status"), 14, "claude"));
        // Nothing typed, nothing to predict.
        assert!(!echo_matches(&cells("PS> "), 4, ""));
        // A long command wrapped onto this row.
        assert!(echo_matches(&cells("--dangerously"), 13, "claude --dangerously"));
    }

    #[test]
    fn truncation_counts_wide_characters_as_two_columns() {
        assert_eq!(truncate_to_columns("a中文b", 4), "a中");
        assert_eq!(truncate_to_columns("a中文b", 5), "a中文");
        assert_eq!(truncate_to_columns("abc", 0), "");
    }

    #[test]
    fn dim_color_stays_between_theme_background_and_foreground() {
        assert_eq!(
            color([1.0, 1.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]),
            [0.48, 0.48, 0.48, 1.0]
        );
        assert_eq!(
            color([0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0, 1.0]),
            [0.52, 0.52, 0.52, 1.0]
        );
    }

    #[test]
    fn pane_with_agy_or_antigravity_does_not_take_predictions() {
        let pane = 910_004;
        unterm_services::ghost_text::forget(pane);
        crate::statsbar::forget(pane as usize);

        // Default facts without agent: takes predictions
        assert!(pane_takes_predictions(pane));

        // When title indicates agy, takes_predictions must be false
        crate::statsbar::set_facts_for_test(
            pane as usize,
            crate::statsbar::Facts {
                title: "agy".into(),
                ..Default::default()
            },
        );
        assert!(!pane_takes_predictions(pane));

        // When process indicates agy.exe, takes_predictions must be false
        crate::statsbar::set_facts_for_test(
            pane as usize,
            crate::statsbar::Facts {
                process: "agy.exe".into(),
                ..Default::default()
            },
        );
        assert!(!pane_takes_predictions(pane));

        // When agent_id indicates antigravity, takes_predictions must be false
        crate::statsbar::set_facts_for_test(
            pane as usize,
            crate::statsbar::Facts {
                agent_id: Some("antigravity".into()),
                ..Default::default()
            },
        );
        assert!(!pane_takes_predictions(pane));

        crate::statsbar::forget(pane as usize);
        unterm_services::ghost_text::forget(pane);
    }
}
