//! The Video section of the Style panel's export area: a Record / Stop button for the selected
//! layer. The panel calls [`video_section`] below the Export section.

use super::{UiState, inspector};
use crate::editor::Editor;
use crate::io::video;
use egui::Ui;

/// Draw the Video section. With one layer selected, Record starts capturing it at the chosen rate; the
/// button then reads Stop with the elapsed time. Where the encoder is missing (anything but
/// macOS) the section stays visible but disabled, with a tooltip saying why.
pub fn video_section(ui: &mut Ui, ed: &mut Editor, st: &mut UiState) {
    let recording = st.video.recording();
    let saving = st.video.busy();
    let one_layer = ed.top_selection().len() == 1;
    let enabled = video::SUPPORTED && !saving && (recording || one_layer);
    let summary = if saving {
        "Saving…".to_string()
    } else if recording {
        format!("Recording {}", video::clock(st.video.elapsed_ms()))
    } else {
        format!("{}x · {} fps", st.video.scale(), st.video.fps())
    };
    let force_open = recording || saving || st.video.offers_save();
    inspector::collapsible_section(
        ui,
        "selected-video",
        "Video",
        false,
        force_open,
        Some(&summary),
        |ui| {
            ui.add_enabled_ui(!recording && !saving, |ui| {
                inspector::grid_row(ui, |ui| {
                    let [w1, w2] = inspector::split_cols::<2>(ui.available_width());
                    for ((n, label), w) in [(1u8, "1x"), (2, "2x")].into_iter().zip([w1, w2]) {
                        let on = st.video.scale() == n;
                        if inspector::toggle_button(ui, label, on, w).clicked() {
                            st.video.scale = n;
                        }
                    }
                });
                inspector::grid_row(ui, |ui| {
                    let [w1, w2] = inspector::split_cols::<2>(ui.available_width());
                    let fps_opts: Vec<(u32, String)> = video::FPS_CHOICES
                        .iter()
                        .map(|&f| (f, format!("{f} fps")))
                        .collect();
                    let fps_refs: Vec<(u32, &str)> =
                        fps_opts.iter().map(|(f, s)| (*f, s.as_str())).collect();
                    if let Some(f) =
                        inspector::combo(ui, "video_fps", st.video.fps(), &fps_refs, w1)
                    {
                        st.video.fps = f;
                    }
                    let cur_len = st.video.max_ms();
                    let popup_id = ui.id().with("video_length_popup");
                    let cur_label = video::LENGTHS
                        .iter()
                        .find(|l| l.1 == cur_len)
                        .map_or("", |l| l.0);
                    let resp = inspector::dropdown_button(
                        ui,
                        popup_id,
                        &format!("Up to {cur_label}"),
                        false,
                        w2,
                    );
                    egui::Popup::menu(&resp)
                        .id(popup_id)
                        .width(w2.max(120.0))
                        .show(|ui| {
                            for (label, ms) in video::LENGTHS {
                                if ui.selectable_label(cur_len == ms, label).clicked() {
                                    st.video.max_ms = ms;
                                    ui.close();
                                }
                            }
                        });
                });
            });
            let text = if saving {
                "Saving…".to_string()
            } else if recording {
                format!(
                    "Stop  {}  ·  {} temp",
                    video::clock(st.video.elapsed_ms()),
                    video::size_label(st.video.spool_bytes)
                )
            } else {
                "Record".to_string()
            };
            let resp = ui
                .add_enabled_ui(enabled, |ui| {
                    inspector::action_button(ui, text, ui.available_width())
                })
                .inner;
            let resp = if !video::SUPPORTED {
                resp.on_disabled_hover_text(video::UNSUPPORTED_HINT)
            } else if !enabled && !saving {
                resp.on_disabled_hover_text("Select one layer to record")
            } else {
                resp
            };
            if resp.clicked() {
                ed.requests.push(st.video.press());
            }
            if st.video.offers_save()
                && inspector::action_button(ui, "Save last recording…", ui.available_width())
                    .clicked()
            {
                ed.requests.push(crate::editor::AppRequest::SaveLastVideo);
            }
            if recording || saving {
                // Keep the timer ticking while the canvas is otherwise idle.
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(if saving {
                        100
                    } else {
                        250
                    }));
            }
        },
    );
}
