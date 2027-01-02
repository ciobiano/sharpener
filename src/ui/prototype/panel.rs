use super::{Player, PrototypeUi, ensure_prototype, flows_in_doc, root_frame_for, save};
use crate::editor::Editor;
use crate::model::prototype::{
    ActionKind, DevicePreset, Easing, Interaction, OverlayPosition, ScreenTransition,
    ScrollBehavior, State, Trigger, primary_solid_fill,
};
use crate::model::{Color, NodeId};
use crate::theme::{self, Icon};
use crate::ui::UiState;
use egui::{Align, ComboBox, DragValue, Layout, RichText, Sense, Stroke, Ui};

fn section_title(ui: &mut Ui, label: &str) {
    ui.label(
        RichText::new(label)
            .font(theme::semibold(theme::CONTROL_LABEL))
            .color(theme::pal(ui).text),
    );
}

fn rule(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(
        r.x_range(),
        r.top(),
        Stroke::new(1.0, theme::pal(ui).separator),
    );
    ui.add_space(4.0);
}

/// Dedicated Prototype mode panel in the right sidebar.
pub fn panel(ui: &mut Ui, ed: &mut Editor, st: &mut UiState) {
    egui::ScrollArea::vertical()
        .id_salt("prototype-panel-scroll")
        .auto_shrink(false)
        .show(ui, |ui| {
            let spacing = ui.spacing_mut();
            spacing.item_spacing.y = 6.0;
            let ids = ed.top_selection();
            let Some(&selected) = ids.first() else {
                flows_overview(ui, ed, st);
                return;
            };
            if ids.len() != 1 {
                ui.label(
                    RichText::new("Select one layer or frame to configure interactions.")
                        .size(theme::SECONDARY)
                        .color(theme::pal(ui).secondary),
                );
                return;
            }
            let Some(frame) = root_frame_for(&ed.doc, selected) else {
                ui.label(
                    RichText::new("Put this layer inside a frame to wire prototype interactions.")
                        .size(theme::SECONDARY)
                        .color(theme::pal(ui).secondary),
                );
                return;
            };
            layer_panel(ui, ed, &mut st.prototype, frame, selected);
        });
}

fn flows_overview(ui: &mut Ui, ed: &mut Editor, st: &mut UiState) {
    let p = theme::pal(ui);
    section_title(ui, "Page flows");
    let flows = flows_in_doc(&ed.doc);
    if flows.is_empty() {
        ui.label(
            RichText::new("Add a frame on the canvas, then select it to set up a flow, scroll behavior, and interactions.")
                .size(theme::SECONDARY)
                .color(p.secondary),
        );
        return;
    }
    let mut launch = None;
    let mut select = None;
    for (id, name) in flows {
        let is_start = ed
            .doc
            .get(id)
            .and_then(|n| n.prototype.as_ref())
            .is_some_and(|f| f.flow_start);
        let interactions_count: usize =
            ed.doc
                .get(id)
                .and_then(|n| n.prototype.as_ref())
                .map_or(0, |f| {
                    f.states
                        .iter()
                        .map(|s| s.effective_interactions().len())
                        .sum()
                });
        egui::Frame::NONE
            .fill(p.control)
            .corner_radius(theme::CARD_RADIUS)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let text_resp = ui
                        .vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(RichText::new(&name).font(theme::medium(theme::BODY)));
                            let sub = if is_start {
                                format!("Flow start · {interactions_count} links")
                            } else {
                                format!("Frame · {interactions_count} links")
                            };
                            ui.label(RichText::new(sub).size(theme::SECONDARY).color(p.secondary));
                        })
                        .response
                        .interact(Sense::click());
                    if text_resp.clicked() {
                        select = Some(id);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::icon_button(ui, Icon::Play, 24.0, false)
                            .on_hover_text("Play from this frame")
                            .clicked()
                        {
                            launch = Some(id);
                        }
                    });
                });
            });
    }
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Select a layer and drag its + handle on the canvas to link to another frame.",
        )
        .size(theme::SECONDARY)
        .color(p.tertiary),
    );
    if let Some(id) = select {
        ed.selection = vec![id];
        ed.revision += 1;
    }
    if let Some(frame) = launch
        && let Some(player) = Player::new(&ed.doc, frame)
    {
        st.player = Some(player);
        st.preview = true;
    }
}

fn layer_panel(
    ui: &mut Ui,
    ed: &mut Editor,
    pui: &mut PrototypeUi,
    frame: NodeId,
    selected: NodeId,
) {
    let p = theme::pal(ui);
    let mut flow = ensure_prototype(&ed.doc, frame);
    if pui.last_frame != Some(frame) {
        pui.last_frame = Some(frame);
        pui.state_index = flow.start;
    }
    pui.state_index = pui.state_index.min(flow.states.len().saturating_sub(1));
    flow.start = flow.start.min(flow.states.len().saturating_sub(1));
    let mut changed = false;

    // Frame header & flow settings.
    let frame_name = ed
        .doc
        .get(frame)
        .map_or("Frame", |n| n.name.as_str())
        .to_owned();
    let layer_name = ed
        .doc
        .get(selected)
        .map_or("Layer", |n| n.name.as_str())
        .to_owned();
    ui.horizontal(|ui| {
        ui.label(RichText::new(&layer_name).font(theme::semibold(theme::BODY)));
        if selected != frame {
            ui.label(
                RichText::new(format!("in {frame_name}"))
                    .size(theme::SECONDARY)
                    .color(p.tertiary),
            );
        }
    });

    rule(ui);
    section_title(ui, "Flow & viewport");
    if ui
        .checkbox(&mut flow.flow_start, "Flow starting point")
        .changed()
    {
        changed = true;
    }
    if flow.flow_start {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Name")
                    .size(theme::SECONDARY)
                    .color(p.secondary),
            );
            if ui
                .add(
                    egui::TextEdit::singleline(&mut flow.flow_name)
                        .hint_text(&frame_name)
                        .desired_width(f32::INFINITY),
                )
                .changed()
            {
                changed = true;
            }
        });
    }

    // Device preset.
    let prev_device = flow.device;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Device")
                .size(theme::SECONDARY)
                .color(p.secondary),
        );
        ComboBox::from_id_salt("proto-device")
            .selected_text(flow.device.label())
            .width(136.0)
            .show_ui(ui, |ui| {
                for preset in DevicePreset::PRESETS {
                    ui.selectable_value(&mut flow.device, preset, preset.label());
                }
            });
    });
    if flow.device != prev_device {
        changed = true;
    }

    // Scroll behavior.
    let prev_scroll = flow.scroll;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Scroll")
                .size(theme::SECONDARY)
                .color(p.secondary),
        );
        ComboBox::from_id_salt("proto-scroll")
            .selected_text(flow.scroll.label())
            .width(136.0)
            .show_ui(ui, |ui| {
                for s in ScrollBehavior::ALL {
                    ui.selectable_value(&mut flow.scroll, s, s.label());
                }
            });
    });
    if flow.scroll != prev_scroll {
        changed = true;
    }

    // Explicit viewport size override (useful for scrollable frames).
    if flow.scroll != ScrollBehavior::None {
        let frame_rect = ed
            .doc
            .get(frame)
            .map_or(crate::geom::Rect::new(0.0, 0.0, 0.0, 0.0), |n| n.rect);
        let (def_w, def_h) = flow.device.size(
            frame_rect,
            flow.scroll,
            flow.viewport_width,
            flow.viewport_height,
        );
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Viewport")
                    .size(theme::SECONDARY)
                    .color(p.secondary),
            );
            let mut w = flow.viewport_width.unwrap_or(def_w);
            if ui
                .add(
                    DragValue::new(&mut w)
                        .range(100.0..=4000.0)
                        .speed(1.0)
                        .prefix("W "),
                )
                .changed()
            {
                flow.viewport_width = Some(w.round());
                changed = true;
            }
            let mut h = flow.viewport_height.unwrap_or(def_h);
            if ui
                .add(
                    DragValue::new(&mut h)
                        .range(100.0..=4000.0)
                        .speed(1.0)
                        .prefix("H "),
                )
                .changed()
            {
                flow.viewport_height = Some(h.round());
                changed = true;
            }
        });
    }

    // Direct children of a frame can be pinned while scrolling.
    if selected != frame && ed.doc.get(selected).and_then(|n| n.parent) == Some(frame) {
        let mut fixed = flow.fixed_layers.contains(&selected);
        if ui
            .checkbox(&mut fixed, "Fix position when scrolling")
            .changed()
        {
            if fixed {
                flow.fixed_layers.insert(selected);
            } else {
                flow.fixed_layers.remove(&selected);
            }
            changed = true;
        }
    }

    // Interactive States.
    ui.add_space(2.0);
    rule(ui);
    ui.horizontal(|ui| {
        section_title(ui, "States");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button("+ State").clicked() {
                let n = flow.states.len() + 1;
                flow.states.push(State {
                    name: format!("State {n}"),
                    ..State::default()
                });
                pui.state_index = flow.states.len() - 1;
                changed = true;
            }
        });
    });
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Start")
                .size(theme::SECONDARY)
                .color(p.secondary),
        );
        if pick_state(ui, "proto-start-state", &flow.states, &mut flow.start, None) {
            changed = true;
        }
        ui.label(
            RichText::new("Edit")
                .size(theme::SECONDARY)
                .color(p.secondary),
        );
        pick_state(
            ui,
            "proto-edit-state",
            &flow.states,
            &mut pui.state_index,
            None,
        );
    });
    let st_idx = pui.state_index;
    if flow.states.len() > 1 {
        let mut name = flow.states[st_idx].name.clone();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("State name")
                    .size(theme::SECONDARY)
                    .color(p.secondary),
            );
            if ui
                .add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY))
                .changed()
            {
                flow.states[st_idx].name = name;
                changed = true;
            }
        });
    }

    // Interactions on the selected layer in the current state.
    ui.add_space(2.0);
    rule(ui);
    let root_targets: Vec<(NodeId, String)> = ed
        .doc
        .root
        .iter()
        .copied()
        .filter(|&id| ed.doc.get(id).is_some_and(|n| n.is_frame()))
        .map(|id| (id, ed.doc.nodes[&id].name.clone()))
        .collect();
    let other_frame = root_targets
        .iter()
        .find(|(id, _)| *id != frame)
        .map(|(id, _)| *id);

    ui.horizontal(|ui| {
        section_title(ui, "Interactions");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button("+ Add").clicked() {
                flow.states[st_idx].migrate_legacy();
                let default_action = if let Some(target) = other_frame {
                    ActionKind::Navigate {
                        target,
                        transition: ScreenTransition::Dissolve,
                        duration_ms: 260,
                        easing: Easing::EaseInOut,
                        preserve_scroll: false,
                    }
                } else if flow.states.len() > 1 {
                    let target_state = usize::from(st_idx == 0);
                    ActionKind::Morph {
                        target_state,
                        duration_ms: 240,
                        easing: Easing::EaseInOut,
                    }
                } else {
                    ActionKind::Back {
                        transition: None,
                        duration_ms: 260,
                    }
                };
                flow.states[st_idx].interactions.push(Interaction {
                    source: selected,
                    trigger: Trigger::Click,
                    action: default_action,
                });
                changed = true;
            }
        });
    });

    let effective_before = flow.states[st_idx].effective_interactions();
    let layer_indices: Vec<usize> = effective_before
        .iter()
        .enumerate()
        .filter_map(|(i, it)| (it.source == selected).then_some(i))
        .collect();
    if layer_indices.is_empty() {
        ui.label(
            RichText::new("No interactions on this layer yet. Click + Add or drag its + handle.")
                .size(theme::SECONDARY)
                .color(p.tertiary),
        );
    } else {
        let mut working = effective_before.clone();
        let mut local_changed = false;
        let mut remove_idx = None;
        for row_idx in layer_indices {
            ui.push_id(("proto-int", st_idx, row_idx), |ui| {
                let mut item = working[row_idx].clone();
                let before = item.clone();
                egui::Frame::NONE
                    .fill(p.control)
                    .corner_radius(theme::CARD_RADIUS)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            pick_trigger(ui, &mut item.trigger);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::icon_button(ui, Icon::Trash, 20.0, false)
                                    .on_hover_text("Remove interaction")
                                    .clicked()
                                {
                                    remove_idx = Some(row_idx);
                                }
                            });
                        });
                        if let Trigger::AfterDelay { delay_ms } = &mut item.trigger {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Delay")
                                        .size(theme::SECONDARY)
                                        .color(p.secondary),
                                );
                                ui.add(DragValue::new(delay_ms).range(0..=30000).suffix(" ms"));
                            });
                        }
                        pick_action(
                            ui,
                            &mut item.action,
                            frame,
                            st_idx,
                            &flow.states,
                            &root_targets,
                        );
                    });
                if item != before {
                    working[row_idx] = item;
                    local_changed = true;
                }
            });
        }
        if let Some(rm) = remove_idx {
            working.remove(rm);
            local_changed = true;
        }
        if local_changed {
            flow.states[st_idx].links.clear();
            flow.states[st_idx].clicks.clear();
            flow.states[st_idx].interactions = working;
            changed = true;
        }
    }

    // Layer overrides in the selected state.
    if selected != frame
        && let Some(node) = ed.doc.get(selected)
    {
        ui.add_space(2.0);
        rule(ui);
        section_title(ui, "State overrides");
        let previous = flow.states[st_idx]
            .layers
            .get(&selected)
            .cloned()
            .unwrap_or_default();
        let mut ov = previous.clone();
        egui::Grid::new("proto-state-overrides")
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                number_row(ui, "X", &mut ov.x, node.rect.x, -1e6..=1e6);
                number_row(ui, "Y", &mut ov.y, node.rect.y, -1e6..=1e6);
                number_row(ui, "Width", &mut ov.width, node.rect.w, 0.0..=1e6);
                number_row(ui, "Height", &mut ov.height, node.rect.h, 0.0..=1e6);
                number_row(
                    ui,
                    "Opacity",
                    &mut ov.opacity,
                    node.style.opacity,
                    0.0..=1.0,
                );
                number_row(
                    ui,
                    "Radius",
                    &mut ov.radius,
                    node.style.corner_radius,
                    0.0..=1e6,
                );

                // Visibility override.
                ui.label(
                    RichText::new("Visible")
                        .size(theme::SECONDARY)
                        .color(p.secondary),
                );
                ui.horizontal(|ui| {
                    let mut vis = ov.visible.unwrap_or(node.visible);
                    if ui.checkbox(&mut vis, "").changed() {
                        ov.visible = (vis != node.visible).then_some(vis);
                    }
                    if ov.visible.is_some() && ui.small_button("Reset").clicked() {
                        ov.visible = None;
                    }
                });
                ui.end_row();

                // Fill color override.
                ui.label(
                    RichText::new("Fill")
                        .size(theme::SECONDARY)
                        .color(p.secondary),
                );
                ui.horizontal(|ui| {
                    let base_fill = primary_solid_fill(node).unwrap_or(Color::WHITE);
                    let cur = ov.fill.unwrap_or(base_fill);
                    let mut rgba = [cur.r, cur.g, cur.b, cur.a];
                    if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                        let next = Color::rgba(rgba[0], rgba[1], rgba[2], rgba[3]);
                        ov.fill = (Some(next) != primary_solid_fill(node)).then_some(next);
                    }
                    if ov.fill.is_some() && ui.small_button("Reset").clicked() {
                        ov.fill = None;
                    }
                });
                ui.end_row();

                // Text override (for text and sticky layers).
                if let Some(base_text) = node.kind.text() {
                    ui.label(
                        RichText::new("Text")
                            .size(theme::SECONDARY)
                            .color(p.secondary),
                    );
                    ui.horizontal(|ui| {
                        let mut text = ov.text.clone().unwrap_or_else(|| base_text.to_owned());
                        if ui
                            .add(egui::TextEdit::singleline(&mut text).desired_width(110.0))
                            .changed()
                        {
                            ov.text = (text != *base_text).then_some(text);
                        }
                        if ov.text.is_some() && ui.small_button("Reset").clicked() {
                            ov.text = None;
                        }
                    });
                    ui.end_row();
                }
            });
        if ov != previous {
            if ov.is_empty() {
                flow.states[st_idx].layers.remove(&selected);
            } else {
                flow.states[st_idx].layers.insert(selected, ov);
            }
            changed = true;
        }
    }

    if changed {
        save(ed, frame, flow);
    }
}

fn pick_state(
    ui: &mut Ui,
    id: &str,
    states: &[State],
    index: &mut usize,
    exclude: Option<usize>,
) -> bool {
    let before = *index;
    ComboBox::from_id_salt(id)
        .selected_text(states.get(*index).map_or("None", |s| s.name.as_str()))
        .width(86.0)
        .show_ui(ui, |ui| {
            for (i, state) in states.iter().enumerate() {
                if exclude != Some(i) {
                    ui.selectable_value(index, i, &state.name);
                }
            }
        });
    *index != before
}

fn pick_trigger(ui: &mut Ui, trigger: &mut Trigger) {
    let mut kind = trigger.kind_str();
    ComboBox::from_id_salt("trigger-kind")
        .selected_text(trigger.label())
        .width(128.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut kind, "click", "On click");
            ui.selectable_value(&mut kind, "hover", "While hovering");
            ui.selectable_value(&mut kind, "press", "While pressing");
            ui.selectable_value(&mut kind, "after-delay", "After delay");
        });
    if kind != trigger.kind_str() {
        *trigger = match kind {
            "hover" => Trigger::Hover,
            "press" => Trigger::Press,
            "after-delay" => Trigger::AfterDelay { delay_ms: 800 },
            _ => Trigger::Click,
        };
    }
}

fn pick_action(
    ui: &mut Ui,
    action: &mut ActionKind,
    frame: NodeId,
    st_idx: usize,
    states: &[State],
    root_targets: &[(NodeId, String)],
) {
    let p = theme::pal(ui);
    let mut kind = match action {
        ActionKind::Navigate { .. } => "navigate",
        ActionKind::Back { .. } => "back",
        ActionKind::OpenOverlay { .. } => "open-overlay",
        ActionKind::CloseOverlay => "close-overlay",
        ActionKind::Morph { .. } => "morph",
    };
    let prev_kind = kind;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Action")
                .size(theme::SECONDARY)
                .color(p.secondary),
        );
        ComboBox::from_id_salt("action-kind")
            .selected_text(action.label())
            .width(128.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut kind, "navigate", "Navigate to frame");
                ui.selectable_value(&mut kind, "back", "Go back");
                ui.selectable_value(&mut kind, "open-overlay", "Open overlay");
                ui.selectable_value(&mut kind, "close-overlay", "Close overlay");
                ui.selectable_value(&mut kind, "morph", "Change state");
            });
    });
    if kind != prev_kind {
        let other = root_targets
            .iter()
            .find(|(id, _)| *id != frame)
            .map(|(id, _)| *id)
            .unwrap_or(frame);
        *action = match kind {
            "back" => ActionKind::Back {
                transition: None,
                duration_ms: 260,
            },
            "open-overlay" => ActionKind::OpenOverlay {
                target: other,
                position: OverlayPosition::Center,
                backdrop: true,
                close_on_outside: true,
                transition: ScreenTransition::Dissolve,
                duration_ms: 240,
            },
            "close-overlay" => ActionKind::CloseOverlay,
            "morph" => ActionKind::Morph {
                target_state: usize::from(st_idx == 0 && states.len() > 1),
                duration_ms: 240,
                easing: Easing::EaseInOut,
            },
            _ => ActionKind::Navigate {
                target: other,
                transition: ScreenTransition::Dissolve,
                duration_ms: 260,
                easing: Easing::EaseInOut,
                preserve_scroll: false,
            },
        };
    }

    match action {
        ActionKind::Navigate {
            target,
            transition,
            duration_ms,
            easing,
            preserve_scroll,
        } => {
            pick_target_frame(ui, "nav-target", target, Some(frame), root_targets);
            pick_transition(ui, "nav-trans", transition);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Speed")
                        .size(theme::SECONDARY)
                        .color(p.secondary),
                );
                ui.add(DragValue::new(duration_ms).range(0..=5000).suffix(" ms"));
                ComboBox::from_id_salt("nav-easing")
                    .selected_text(easing.label())
                    .width(92.0)
                    .show_ui(ui, |ui| {
                        for e in Easing::ALL {
                            ui.selectable_value(easing, e, e.label());
                        }
                    });
            });
            ui.checkbox(preserve_scroll, "Preserve scroll position");
        }
        ActionKind::Back { .. } | ActionKind::CloseOverlay => {}
        ActionKind::OpenOverlay {
            target,
            position,
            backdrop,
            close_on_outside,
            transition,
            duration_ms,
        } => {
            pick_target_frame(ui, "ov-target", target, Some(frame), root_targets);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Position")
                        .size(theme::SECONDARY)
                        .color(p.secondary),
                );
                ComboBox::from_id_salt("ov-pos")
                    .selected_text(position.label())
                    .width(108.0)
                    .show_ui(ui, |ui| {
                        for pos in OverlayPosition::ALL {
                            ui.selectable_value(position, pos, pos.label());
                        }
                    });
            });
            pick_transition(ui, "ov-trans", transition);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Speed")
                        .size(theme::SECONDARY)
                        .color(p.secondary),
                );
                ui.add(DragValue::new(duration_ms).range(0..=5000).suffix(" ms"));
            });
            ui.checkbox(backdrop, "Dim backdrop");
            ui.checkbox(close_on_outside, "Close on outside click");
        }
        ActionKind::Morph {
            target_state,
            duration_ms,
            easing,
        } => {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("State")
                        .size(theme::SECONDARY)
                        .color(p.secondary),
                );
                pick_state(ui, "morph-state", states, target_state, Some(st_idx));
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Speed")
                        .size(theme::SECONDARY)
                        .color(p.secondary),
                );
                ui.add(DragValue::new(duration_ms).range(0..=5000).suffix(" ms"));
                ComboBox::from_id_salt("morph-easing")
                    .selected_text(easing.label())
                    .width(92.0)
                    .show_ui(ui, |ui| {
                        for e in Easing::ALL {
                            ui.selectable_value(easing, e, e.label());
                        }
                    });
            });
        }
    }
}

fn pick_target_frame(
    ui: &mut Ui,
    id: &str,
    target: &mut NodeId,
    exclude: Option<NodeId>,
    root_targets: &[(NodeId, String)],
) {
    let p = theme::pal(ui);
    let label = root_targets
        .iter()
        .find(|(nid, _)| nid == target)
        .map_or("Select frame…", |(_, n)| n.as_str());
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Frame")
                .size(theme::SECONDARY)
                .color(p.secondary),
        );
        ComboBox::from_id_salt(id)
            .selected_text(label)
            .width(128.0)
            .show_ui(ui, |ui| {
                for (nid, name) in root_targets {
                    if exclude != Some(*nid) {
                        ui.selectable_value(target, *nid, name);
                    }
                }
            });
    });
}

fn pick_transition(ui: &mut Ui, id: &str, trans: &mut ScreenTransition) {
    let p = theme::pal(ui);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Animate")
                .size(theme::SECONDARY)
                .color(p.secondary),
        );
        ComboBox::from_id_salt(id)
            .selected_text(trans.label())
            .width(128.0)
            .show_ui(ui, |ui| {
                for t in ScreenTransition::ALL {
                    ui.selectable_value(trans, t, t.label());
                }
            });
    });
}

fn number_row(
    ui: &mut Ui,
    label: &str,
    value: &mut Option<f64>,
    base: f64,
    range: std::ops::RangeInclusive<f64>,
) {
    let p = theme::pal(ui);
    ui.label(
        RichText::new(label)
            .size(theme::SECONDARY)
            .color(p.secondary),
    );
    ui.horizontal(|ui| {
        let mut displayed = value.unwrap_or(base);
        if ui
            .add(
                DragValue::new(&mut displayed)
                    .range(range)
                    .speed(if label == "Opacity" { 0.01 } else { 1.0 }),
            )
            .changed()
        {
            *value = (displayed != base).then_some(displayed);
        }
        if value.is_some() && ui.small_button("Reset").clicked() {
            *value = None;
        }
    });
    ui.end_row();
}
