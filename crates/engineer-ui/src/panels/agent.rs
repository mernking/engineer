//! Agent panel (bottom tab): transcript, input, Send/Stop.
//! Pure view over desktop-owned agent state; sending a prompt or
//! pressing Stop is reported to the desktop, which runs the agent
//! worker thread and executes tool calls.

use egui::{Key, ScrollArea, Ui};

/// Read-only agent state for one frame. `lines` are (kind, text) with
/// kind in {"user", "assistant", "tool", "error", "system"}.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgentView {
    pub lines: Vec<(String, String)>,
    pub running: bool,
    /// A write/exec tool call awaiting human approval (Ask/Auto tiers).
    pub pending: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgentOutput {
    /// Prompt text submitted this frame.
    pub send: Option<String>,
    pub stop: bool,
    /// Approve the pending tool call.
    pub approve: bool,
    /// Deny the pending tool call.
    pub deny: bool,
}

pub fn draw_agent(ui: &mut Ui, view: &AgentView, input: &mut String) -> AgentOutput {
    let mut output = AgentOutput::default();

    ui.vertical(|ui| {
        let transcript_height = (ui.available_height() - 40.0).max(60.0);
        ScrollArea::vertical()
            .id_salt("agent_transcript")
            .auto_shrink([false, false])
            .max_height(transcript_height)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if view.lines.is_empty() {
                    ui.weak("No agent conversation yet. Ask the assistant to list robots, move a joint, solve IK, or write and run a controller.");
                }
                for (kind, text) in &view.lines {
                    let (prefix, color): (&str, Option<egui::Color32>) = match kind.as_str() {
                        "user" => ("You: ", None),
                        "assistant" => ("Assistant: ", None),
                        "tool" => ("Tool: ", Some(ui.visuals().weak_text_color())),
                        "error" => ("Error: ", Some(ui.visuals().warn_fg_color)),
                        _ => ("", Some(ui.visuals().weak_text_color())),
                    };
                    ui.horizontal_wrapped(|ui| {
                        if !prefix.is_empty() {
                            match color {
                                Some(c) => {
                                    ui.colored_label(c, egui::RichText::new(prefix).strong());
                                }
                                None => {
                                    ui.strong(prefix);
                                }
                            }
                        }
                        match color {
                            Some(c) if kind == "error" => {
                                ui.colored_label(c, text);
                            }
                            _ => {
                                ui.label(text);
                            }
                        }
                    });
                }
                if view.running {
                    ui.weak("Agent working… (Stop to cancel)");
                }
            });

        if let Some(pending) = &view.pending {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("Approval needed: {pending}"),
            );
            ui.horizontal(|ui| {
                if ui.button("Approve").clicked() {
                    output.approve = true;
                }
                if ui.button("Deny").clicked() {
                    output.deny = true;
                }
                ui.weak("The agent is paused until you decide.");
            });
        }

        ui.separator();
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 170.0).max(120.0);
            let response = ui.add(
                egui::TextEdit::singleline(input)
                    .hint_text("Ask the assistant...")
                    .desired_width(width),
            );
            let enter_pressed = response.lost_focus()
                && ui.input(|i| i.key_pressed(Key::Enter));
            let send_clicked = ui
                .add_enabled(!view.running, egui::Button::new("Send"))
                .clicked();
            if ui.add_enabled(view.running, egui::Button::new("Stop")).clicked() {
                output.stop = true;
            }
            if (enter_pressed || send_clicked) && !input.trim().is_empty() {
                output.send = Some(std::mem::take(input));
            }
        });
    });

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_view_by_default() {
        let view = AgentView::default();
        assert!(view.lines.is_empty());
        assert!(!view.running);
    }
}
