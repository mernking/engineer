//! Programs panel — C++ robot programs: file list, code editor, build/run.
//!
//! The panel is a pure view over desktop-owned state: it reports commands
//! and source edits; building/running/saving happen in the desktop app.
//!
//! The editor has C++ syntax highlighting (keywords, strings, comments,
//! numbers, preprocessor lines — all colors derived from the active theme
//! visuals) and word completion: typing 2+ identifier characters offers
//! SDK methods, robot/joint names from the project, and other words
//! already in the file. Click a suggestion, or press Enter to accept the
//! first one.

use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{
    Color32, FontId, Id, Key, Popup, ScrollArea, TextEdit, TextFormat, TextStyle, Ui,
};

/// Read-only programs state for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgramsView {
    pub files: Vec<String>,
    /// Open editor tabs (program-relative paths), in display order.
    pub tabs: Vec<String>,
    pub selected: String,
    pub build_status: String,
    pub running: bool,
    /// Extra completion words (robot and joint names from the project).
    pub words: Vec<String>,
}

/// Actions requested from the Programs panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProgramCommand {
    Open(String),
    /// Open the selected file in the user's external editor/IDE.
    OpenExternal,
    Build,
    Run,
    Stop,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgramsOutput {
    pub command: Option<ProgramCommand>,
    pub source_changed: bool,
    /// Open this file in a new editor tab.
    pub open_tab: Option<String>,
    /// Close this editor tab.
    pub close_tab: Option<String>,
    /// Make this editor tab active.
    pub activate_tab: Option<String>,
}

fn display_name(rel_path: &str) -> String {
    std::path::Path::new(rel_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| rel_path.to_string())
}

// ---------------------------------------------------------------------------
// Syntax highlighting
// ---------------------------------------------------------------------------

/// Theme-derived editor colors (every color comes from the active egui
/// visuals, which are built from the app's theme tokens).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Palette {
    text: Color32,
    comment: Color32,
    keyword: Color32,
    string: Color32,
    number: Color32,
    preprocessor: Color32,
}

fn palette(ui: &Ui) -> Palette {
    let visuals = ui.visuals();
    Palette {
        text: visuals.text_color(),
        comment: visuals.weak_text_color(),
        keyword: visuals.selection.stroke.color,
        string: visuals.hyperlink_color,
        number: visuals.warn_fg_color,
        preprocessor: visuals.selection.stroke.color,
    }
}

const KEYWORDS: &[&str] = &[
    "alignas", "alignof", "auto", "bool", "break", "case", "catch", "char", "class", "const",
    "constexpr", "continue", "decltype", "default", "delete", "do", "double", "else", "enum",
    "explicit", "export", "extern", "false", "float", "for", "friend", "goto", "if", "inline",
    "int", "long", "mutable", "namespace", "new", "noexcept", "nullptr", "operator", "private",
    "protected", "public", "return", "short", "signed", "sizeof", "static", "static_cast",
    "struct", "switch", "template", "this", "throw", "true", "try", "typedef", "typeid",
    "typename", "union", "unsigned", "using", "virtual", "void", "volatile", "while",
    // Python keywords.
    "def", "elif", "lambda", "pass", "raise", "except", "finally", "with", "as", "from",
    "import", "global", "nonlocal", "assert", "del", "yield", "async", "await", "is", "in",
    "not", "and", "or", "True", "False", "None",
    // Rust keywords/types.
    "fn", "let", "mut", "pub", "impl", "match", "loop", "move", "ref", "super", "crate", "mod",
    "where", "dyn", "trait", "unsafe", "Some", "Ok", "Err", "Vec", "String", "Option",
    "Result",
    // SDK types read as keywords while editing robot programs.
    "Simulation", "MotorState",
];

fn push_token(tokens: &mut Vec<(String, Color32)>, text: String, color: Color32) {
    if text.is_empty() {
        return;
    }
    if let Some((last_text, last_color)) = tokens.last_mut() {
        if *last_color == color {
            last_text.push_str(&text);
            return;
        }
    }
    tokens.push((text, color));
}

/// Tokenize C++ source into (text, color) runs. Runs always concatenate
/// back to the exact input.
fn highlight_tokens(text: &str, palette: Palette) -> Vec<(String, Color32)> {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut tokens: Vec<(String, Color32)> = Vec::new();
    let mut i = 0usize;
    let mut at_line_start = true;

    while i < len {
        let c = chars[i];

        if c.is_whitespace() {
            let start = i;
            while i < len && chars[i].is_whitespace() {
                if chars[i] == '\n' {
                    at_line_start = true;
                } else if chars[i] != ' ' && chars[i] != '\t' && chars[i] != '\r' {
                    at_line_start = false;
                }
                i += 1;
            }
            push_token(&mut tokens, chars[start..i].iter().collect(), palette.text);
            continue;
        }

        let line_start = at_line_start;
        at_line_start = false;

        // Preprocessor directive: whole line.
        if c == '#' && line_start {
            let start = i;
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            push_token(&mut tokens, chars[start..i].iter().collect(), palette.preprocessor);
            continue;
        }

        // Line comment.
        if c == '/' && i + 1 < len && chars[i + 1] == '/' {
            let start = i;
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            push_token(&mut tokens, chars[start..i].iter().collect(), palette.comment);
            continue;
        }

        // Block comment.
        if c == '/' && i + 1 < len && chars[i + 1] == '*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(len);
            push_token(&mut tokens, chars[start..i].iter().collect(), palette.comment);
            continue;
        }

        // String / char literal.
        if c == '"' || c == '\'' {
            let quote = c;
            let start = i;
            i += 1;
            while i < len && chars[i] != quote && chars[i] != '\n' {
                if chars[i] == '\\' {
                    i += 1; // skip the escaped character
                }
                i += 1;
            }
            if i < len && chars[i] == quote {
                i += 1;
            }
            push_token(&mut tokens, chars[start..i].iter().collect(), palette.string);
            continue;
        }

        // Identifier / keyword.
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let color = if KEYWORDS.contains(&word.as_str()) {
                palette.keyword
            } else {
                palette.text
            };
            push_token(&mut tokens, word, color);
            continue;
        }

        // Number.
        if c.is_ascii_digit() || (c == '.' && i + 1 < len && chars[i + 1].is_ascii_digit()) {
            let start = i;
            while i < len
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_')
            {
                i += 1;
            }
            // Exponent sign, e.g. 1e-3 (kept inside the number token).
            push_token(&mut tokens, chars[start..i].iter().collect(), palette.number);
            continue;
        }

        // Single punctuation character.
        push_token(&mut tokens, c.to_string(), palette.text);
        i += 1;
    }

    tokens
}

fn highlight_job(text: &str, font_id: FontId, palette: Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (token, color) in highlight_tokens(text, palette) {
        job.append(
            &token,
            0.0,
            TextFormat {
                font_id: font_id.clone(),
                color,
                ..Default::default()
            },
        );
    }
    job
}

// ---------------------------------------------------------------------------
// Word completion
// ---------------------------------------------------------------------------

/// SDK names offered by completion, in priority order (C++ methods and
/// the equivalent C free functions over the same transport).
pub const SDK_WORDS: &[&str] = &[
    "Simulation",
    "MotorState",
    "engineer_sim",
    "engineer_sim_new",
    "engineer_sim_free",
    "engineer_set_joint",
    "engineer_get_joint",
    "engineer_set_motor_mode",
    "engineer_set_velocity",
    "engineer_set_torque",
    "engineer_set_motor_enabled",
    "engineer_get_motor",
    "engineer_list_joint_names",
    "engineer_get_time",
    "engineer_sleep_ms",
    "engineer_last_error",
    "engineer_log",
    "set_joint",
    "get_joint",
    "set_motor_mode",
    "set_velocity",
    "set_torque",
    "set_motor_enabled",
    "get_motor",
    "list_joint_names",
    "get_time",
    "sleep_ms",
    "last_error",
    "log",
    "position",
    "velocity",
    "torque",
    "disabled",
];

const MAX_SUGGESTIONS: usize = 8;

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The identifier immediately left of `cursor` (char index):
/// returns (start_char, prefix).
fn word_at_cursor(source: &str, cursor: usize) -> (usize, String) {
    let chars: Vec<char> = source.chars().collect();
    let mut start = cursor.min(chars.len());
    while start > 0 && is_word_char(chars[start - 1]) {
        start -= 1;
    }
    (start, chars[start..cursor.min(chars.len())].iter().collect())
}

/// Distinct identifier words already present in the document, in order of
/// first appearance (the classic "complete words from this document").
fn doc_words(source: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for c in source.chars().chain(std::iter::once(' ')) {
        if is_word_char(c) {
            current.push(c);
        } else {
            if current.chars().count() >= 2 && !words.contains(&current) {
                words.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
    }
    words
}

/// Candidates for `prefix`: SDK words first, then project words (robot /
/// joint names), then other words from the document.
fn completion_candidates(prefix: &str, project_words: &[String], source: &str) -> Vec<String> {
    if prefix.chars().count() < 2 {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    let consider = |word: &str, out: &mut Vec<String>| {
        if word.starts_with(prefix) && word != prefix && !out.iter().any(|w| w == word) {
            out.push(word.to_string());
        }
    };
    for word in SDK_WORDS {
        consider(word, &mut out);
    }
    for word in project_words {
        consider(word, &mut out);
    }
    for word in doc_words(source) {
        consider(&word, &mut out);
        if out.len() >= MAX_SUGGESTIONS {
            break;
        }
    }
    out.truncate(MAX_SUGGESTIONS);
    out
}

fn byte_index(source: &str, char_index: usize) -> usize {
    source
        .char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(source.len())
}

/// Replace the `prefix_len` characters starting at `start` (char indexes)
/// with `word`. Returns the new cursor char index.
fn apply_completion(source: &mut String, start: usize, prefix_len: usize, word: &str) -> usize {
    let byte_start = byte_index(source, start);
    let byte_end = byte_index(source, start + prefix_len);
    source.replace_range(byte_start..byte_end, word);
    start + word.chars().count()
}

fn set_editor_cursor(ui: &Ui, editor_id: Id, char_pos: usize) {
    let mut state =
        egui::widgets::text_edit::TextEditState::load(ui.ctx(), editor_id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(char_pos))));
    state.store(ui.ctx(), editor_id);
}

/// Completion state carried between frames (for Enter-to-accept, which
/// must intercept the Enter key before the TextEdit processes it).
#[derive(Clone, Debug)]
struct CompletionCache {
    editor_id: Id,
    start: usize,
    prefix_len: usize,
    prefix: String,
    candidates: Vec<String>,
}

impl Default for CompletionCache {
    fn default() -> Self {
        Self {
            editor_id: Id::new("program_editor"),
            start: 0,
            prefix_len: 0,
            prefix: String::new(),
            candidates: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------

/// Draw the Programs panel. `source` is the persistent editor buffer
/// (owned by `UiState`); the caller saves it when `source_changed`.
pub fn draw_programs(ui: &mut Ui, view: &ProgramsView, source: &mut String) -> ProgramsOutput {
    let mut output = ProgramsOutput::default();
    let cache_id = Id::new("program_completion_cache");

    ui.vertical(|ui| {
        ui.heading("Programs");
        ui.separator();

        // Toolbar directly above the editor (where the code is written):
        // Build/Run/Stop act on the active tab; Open lists program files.
        ui.horizontal(|ui| {
            let has_file = !view.selected.is_empty();
            if ui
                .add_enabled(!view.running && has_file, egui::Button::new("Build"))
                .clicked()
            {
                output.command = Some(ProgramCommand::Build);
            }
            if ui
                .add_enabled(!view.running && has_file, egui::Button::new("Run"))
                .clicked()
            {
                output.command = Some(ProgramCommand::Run);
            }
            if ui.add_enabled(view.running, egui::Button::new("Stop")).clicked() {
                output.command = Some(ProgramCommand::Stop);
            }
            if ui
                .add_enabled(has_file, egui::Button::new("Open externally..."))
                .clicked()
            {
                output.command = Some(ProgramCommand::OpenExternal);
            }
            ui.menu_button("Open...", |ui| {
                if view.files.is_empty() {
                    ui.weak("No program files yet.");
                }
                for file in &view.files {
                    if ui.button(display_name(file)).clicked() {
                        output.open_tab = Some(file.clone());
                        ui.close();
                    }
                }
            });
        });
        if view.running {
            ui.label("Running… (Stop to end)");
        } else if !view.selected.is_empty() && !view.build_status.is_empty() {
            ui.weak(&view.build_status);
        }

        // Tab bar: open files, horizontally scrollable, each closable.
        if view.tabs.is_empty() {
            ui.weak("No file open. Use Open... above, or create a controller from the Explorer.");
        } else {
            ScrollArea::horizontal()
                .id_salt("program_tabs_scroll")
                .auto_shrink([true, true])
                .max_height(28.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for tab in &view.tabs {
                            let is_active = view.selected == *tab;
                            if ui
                                .selectable_label(is_active, display_name(tab))
                                .clicked()
                            {
                                output.activate_tab = Some(tab.clone());
                            }
                            if ui.small_button("x").on_hover_text("Close tab").clicked() {
                                output.close_tab = Some(tab.clone());
                            }
                            ui.add_space(2.0);
                        }
                    });
                });
        }

        ui.separator();

        // Enter-to-accept: if last frame cached suggestions and the
        // editor still has focus with the same prefix, accept the first
        // suggestion and consume the Enter before the TextEdit sees it.
        let cache: Option<CompletionCache> = ui.data_mut(|d| d.get_temp(cache_id));
        if let Some(cache) = cache.clone() {
            let focused = ui.ctx().memory(|m| m.focused()) == Some(cache.editor_id);
            if focused && !cache.candidates.is_empty() {
                let (start, prefix) = word_at_cursor(source, cache.start + cache.prefix_len);
                if start == cache.start && prefix == cache.prefix {
                    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter)) {
                        let new_cursor = apply_completion(
                            source,
                            cache.start,
                            cache.prefix_len,
                            &cache.candidates[0],
                        );
                        set_editor_cursor(ui, cache.editor_id, new_cursor);
                        output.source_changed = true;
                        ui.data_mut(|d| d.remove_temp::<CompletionCache>(cache_id));
                    }
                }
            }
        }

        let font_id = ui
            .style()
            .text_styles
            .get(&TextStyle::Monospace)
            .cloned()
            .unwrap_or_else(|| FontId::monospace(13.0));
        let colors = palette(ui);
        let mut new_cache: Option<CompletionCache> = None;
        let mut chosen: Option<String> = None;

        // Fill the rest of the panel height (VSCode-style editor area).
        let editor_height = ui.available_height();
        ScrollArea::vertical()
            .id_salt("program_editor_scroll")
            .auto_shrink([false, false])
            .max_height(editor_height)
            .show(ui, |ui| {
                // Grow the editor to fill the scroll viewport height.
                let row_height = ui.text_style_height(&TextStyle::Monospace);
                let rows = ((ui.available_height() / row_height.max(1.0)) as usize).clamp(5, 500);
                let mut layouter = move |ui: &Ui, string: &dyn egui::TextBuffer, wrap_width: f32| {
                    let mut job = highlight_job(string.as_str(), font_id.clone(), colors);
                    job.wrap.max_width = wrap_width;
                    ui.fonts_mut(|f| f.layout_job(job))
                };
                let editor = TextEdit::multiline(source)
                    .code_editor()
                    .layouter(&mut layouter)
                    .desired_width(f32::INFINITY)
                    .desired_rows(rows)
                    .show(ui);
                if editor.response.changed() {
                    // changed() also fires on completion application below;
                    // flagging again is harmless (save is idempotent).
                    output.source_changed = true;
                }

                if editor.response.has_focus() {
                    if let Some(range) = &editor.cursor_range {
                        let cursor = range.primary.index.0;
                        let (start, prefix) = word_at_cursor(source, cursor);
                        let candidates =
                            completion_candidates(&prefix, &view.words, source);
                        ui.data_mut(|d| {
                            if candidates.is_empty() {
                                d.remove_temp::<CompletionCache>(cache_id);
                            }
                        });
                        if !candidates.is_empty() {
                            new_cache = Some(CompletionCache {
                                editor_id: editor.response.id,
                                start,
                                prefix_len: prefix.chars().count(),
                                prefix: prefix.clone(),
                                candidates: candidates.clone(),
                            });

                            let mut picked: Option<String> = None;
                            Popup::from_response(&editor.response.response)
                                .width(260.0)
                                .show(|ui| {
                                    ui.weak("Suggestions — click, or Enter accepts first");
                                    for candidate in &candidates {
                                        if ui.button(candidate).clicked() {
                                            picked = Some(candidate.clone());
                                        }
                                    }
                                });
                            chosen = picked;
                        }
                    }
                }
            });

        if let Some(cache) = new_cache {
            ui.data_mut(|d| d.insert_temp(cache_id, cache));
        }
        if let Some(word) = chosen {
            // Recompute the prefix range at apply time (the popup click
            // cannot have moved the editor cursor).
            let cached: Option<CompletionCache> = ui.data_mut(|d| d.get_temp(cache_id));
            if let Some(cache) = cached {
                let new_cursor =
                    apply_completion(source, cache.start, cache.prefix_len, &word);
                set_editor_cursor(ui, cache.editor_id, new_cursor);
                output.source_changed = true;
                ui.data_mut(|d| d.remove_temp::<CompletionCache>(cache_id));
            }
        }

        // (Build/Run/Stop live in the toolbar above the editor.)
    });

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_palette() -> Palette {
        Palette {
            text: Color32::GRAY,
            comment: Color32::DARK_GRAY,
            keyword: Color32::RED,
            string: Color32::GREEN,
            number: Color32::YELLOW,
            preprocessor: Color32::BLUE,
        }
    }

    #[test]
    fn highlighting_preserves_the_exact_text() {
        let source = "#include \"engineer.hpp\"\n// цена comment with \"quotes\"\nint main() {\n    double x = 0.5; /* block */ auto s = \"hi\\n\";\n    return x > 0 ? 1 : 0;\n}\n";
        let tokens = highlight_tokens(source, test_palette());
        let joined: String = tokens.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(joined, source);
    }

    #[test]
    fn highlighting_colors_keywords_strings_and_comments() {
        let p = test_palette();
        let tokens = highlight_tokens("int x; // hi\n\"str\" 42\n#include <cmath>", p);
        let color_of = |needle: &str| {
            tokens
                .iter()
                .find(|(t, _)| t.contains(needle))
                .map(|(_, c)| *c)
        };
        assert_eq!(color_of("int"), Some(p.keyword));
        assert_eq!(color_of("// hi"), Some(p.comment));
        assert_eq!(color_of("\"str\""), Some(p.string));
        assert_eq!(color_of("42"), Some(p.number));
        assert_eq!(color_of("#include"), Some(p.preprocessor));
    }

    #[test]
    fn completion_offers_sdk_project_and_document_words() {
        let project_words = vec!["sample_arm".to_string(), "shoulder_yaw".to_string()];
        let source = "sim.set_joi";
        let (_start, prefix) = word_at_cursor(source, source.chars().count());
        assert_eq!(prefix, "set_joi");
        let candidates = completion_candidates(&prefix, &project_words, source);
        assert_eq!(candidates, vec!["set_joint".to_string()]);

        let candidates = completion_candidates("sh", &project_words, "int sh");
        assert!(candidates.contains(&"shoulder_yaw".to_string()), "{candidates:?}");

        // One character is too early to suggest.
        assert!(completion_candidates("s", &project_words, "s").is_empty());
    }

    #[test]
    fn applying_a_completion_replaces_only_the_typed_prefix() {
        let mut source = "sim.set_joi(\"x\", 1);".to_string();
        let (start, prefix) = word_at_cursor(&source, 11);
        let cursor = apply_completion(&mut source, start, prefix.chars().count(), "set_joint");
        assert_eq!(source, "sim.set_joint(\"x\", 1);");
        assert_eq!(source.chars().take(cursor).collect::<String>(), "sim.set_joint");
    }

    #[test]
    fn empty_view_by_default() {
        let view = ProgramsView::default();
        assert!(view.files.is_empty());
        assert!(!view.running);
    }
}
