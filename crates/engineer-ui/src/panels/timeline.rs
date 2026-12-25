//! Timeline panel — transport controls, scrubber, and keyframe chips.

use egui::{Slider, Ui};

use crate::shell::{TimelineCommand, TimelineView};

/// Draw the timeline controls. Returns a command when the user acts.
pub fn draw_timeline(ui: &mut Ui, view: &TimelineView) -> Option<TimelineCommand> {
    let mut command: Option<TimelineCommand> = None;
    let has_keyframes = !view.keyframe_times.is_empty();

    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let play_label = if view.playing { "Pause" } else { "Play" };
            if ui.add_enabled(has_keyframes, egui::Button::new(play_label)).clicked() {
                command = Some(TimelineCommand::TogglePlay);
            }
            if ui
                .add_enabled(view.playing || view.time > 0.0, egui::Button::new("Stop"))
                .clicked()
            {
                command = Some(TimelineCommand::Stop);
            }
            ui.label(format!("{:.2}s / {:.2}s", view.time, view.duration));

            let mut speed = view.speed;
            if ui
                .add(Slider::new(&mut speed, 0.1..=3.0).text("Speed").suffix("x"))
                .changed()
            {
                command = Some(TimelineCommand::SetSpeed(speed));
            }
        });

        let mut time = view.time;
        let scrub = Slider::new(&mut time, 0.0..=view.duration.max(0.1)).text("Playhead");
        if ui.add_enabled(has_keyframes, scrub).changed() {
            command = Some(TimelineCommand::Scrub(time));
        }

        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(view.has_robots, egui::Button::new("Add keyframe at playhead"))
                .clicked()
            {
                command = Some(TimelineCommand::AddKeyframe);
            }
            if has_keyframes {
                ui.separator();
                ui.label("Keyframes:");
                for t in &view.keyframe_times {
                    if ui.small_button(format!("{t:.2}s")).clicked() {
                        command = Some(TimelineCommand::Scrub(*t));
                    }
                    if ui.small_button("x").clicked() {
                        command = Some(TimelineCommand::RemoveKeyframe(*t));
                    }
                }
            } else {
                ui.weak("No keyframes yet. Pose the joints, then add one at the playhead.");
            }
        });
    });

    command
}

#[cfg(test)]
mod tests {
    use crate::shell::TimelineView;

    fn view() -> TimelineView {
        TimelineView {
            time: 0.5,
            duration: 2.0,
            playing: false,
            keyframe_times: vec![0.0, 2.0],
            speed: 1.0,
            has_robots: true,
        }
    }

    #[test]
    fn empty_timeline_view_has_no_keyframes() {
        let v = TimelineView { keyframe_times: vec![], ..view() };
        assert!(v.keyframe_times.is_empty());
    }
}
