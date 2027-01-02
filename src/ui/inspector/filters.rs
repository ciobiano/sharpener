//! The Filters section of the inspector: CSS `filter` (Layer) and `backdrop-filter` (Backdrop)
//! lists, edited as one list of rows. Each row has a type menu grouped under Layer and
//! Backdrop, a value field with its unit, a visibility toggle and remove.

use super::{
    accordion_header, add_remove, animated_body, apply, dropdown_button, grid_row, num_input,
    row_main_w, split_cols, visibility,
};
use crate::editor::Editor;
use crate::model::{Filter, FilterKind, Node, NodeId};
use egui::Ui;

/// A row's place: (backdrop, index in that list).
type Slot = (bool, usize);

fn name(k: FilterKind) -> &'static str {
    match k {
        FilterKind::Blur => "Blur",
        FilterKind::Brightness => "Brightness",
        FilterKind::Contrast => "Contrast",
        FilterKind::Grayscale => "Grayscale",
        FilterKind::HueRotate => "Hue rotate",
        FilterKind::Invert => "Invert",
        FilterKind::Saturate => "Saturation",
        FilterKind::Sepia => "Sepia",
    }
}

fn unit(k: FilterKind) -> &'static str {
    match k {
        FilterKind::Blur => "px",
        FilterKind::HueRotate => "deg",
        _ => "%",
    }
}

/// The allowed values, as in Paper: blur and the 100%-neutral functions have no upper limit.
pub fn range(k: FilterKind) -> std::ops::RangeInclusive<f64> {
    match k {
        FilterKind::Blur => 0.0..=1000.0,
        FilterKind::Brightness | FilterKind::Contrast | FilterKind::Saturate => 0.0..=1000.0,
        FilterKind::Grayscale | FilterKind::Invert | FilterKind::Sepia => 0.0..=100.0,
        FilterKind::HueRotate => -3600.0..=3600.0,
    }
}

/// Clamp a typed value to its range; hue rotation wraps at 360.
pub fn normalize(k: FilterKind, v: f64) -> f64 {
    match k {
        FilterKind::HueRotate => v.rem_euclid(360.0),
        _ => v.clamp(*range(k).start(), *range(k).end()),
    }
}

fn list_mut(n: &mut Node, backdrop: bool) -> &mut Vec<Filter> {
    if backdrop {
        &mut n.style.backdrop_filters
    } else {
        &mut n.style.filters
    }
}

/// Move a filter to the other list (or change its kind in place) and keep it visible.
fn retarget(n: &mut Node, from: Slot, to_backdrop: bool, kind: FilterKind) {
    let Some(f) = list_mut(n, from.0).get(from.1).copied() else {
        return;
    };
    let f = Filter {
        kind,
        value: if kind == f.kind {
            f.value
        } else {
            kind.default_value()
        },
        visible: true,
    };
    if from.0 == to_backdrop {
        list_mut(n, from.0)[from.1] = f;
    } else {
        list_mut(n, from.0).remove(from.1);
        list_mut(n, to_backdrop).push(f);
    }
}

/// Add a Blur 4px layer filter.
pub fn add_default(n: &mut Node) {
    n.style.filters.push(Filter::default());
}

pub fn section(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], first: &Node) {
    let rows: Vec<(Slot, Filter)> = first
        .style
        .filters
        .iter()
        .copied()
        .enumerate()
        .map(|(i, f)| ((false, i), f))
        .chain(
            first
                .style
                .backdrop_filters
                .iter()
                .copied()
                .enumerate()
                .map(|(i, f)| ((true, i), f)),
        )
        .collect();
    let empty = rows.is_empty();
    let summary = match rows.len() {
        0 => None,
        1 => Some("1 filter".to_string()),
        n => Some(format!("{n} filters")),
    };
    let id = ui.id().with(("inspector-fold", "selected-filters"));
    let mut add = false;
    let (title, open) = accordion_header(
        ui,
        id,
        "Filters",
        empty,
        true,
        false,
        summary.as_deref(),
        |ui| {
            add = add_remove(ui, true, "Add filter");
        },
    );
    if add || title {
        ui.data_mut(|d| d.insert_temp(id, true));
        apply(ed, "filters", ids, add_default);
    }
    if empty {
        return;
    }
    animated_body(ui, id, open || add, |ui| {
        for (slot, f) in rows {
            ui.push_id(("filter", slot), |ui| row(ui, ed, ids, slot, f));
        }
    });
}

fn row(ui: &mut Ui, ed: &mut Editor, ids: &[NodeId], slot: Slot, f: Filter) {
    let set = |ed: &mut Editor, g: &dyn Fn(&mut Filter)| {
        apply(ed, "filters", ids, |n| {
            if let Some(x) = list_mut(n, slot.0).get_mut(slot.1) {
                g(x);
                // Editing a hidden filter shows it again.
                x.visible = true;
            }
        });
    };
    let mut chosen: Option<(bool, FilterKind)> = None;
    grid_row(ui, |ui| {
        let w = row_main_w(ui, 2);
        let label = format!(
            "{}{}",
            if slot.0 { "Backdrop " } else { "" },
            name(f.kind).to_lowercase_if(slot.0)
        );
        let popup_id = ui.id().with("filter-kind-popup");
        let resp = dropdown_button(ui, popup_id, &label, false, w);
        crate::ui::dropdown::Dropdown::new(&resp)
            .id(popup_id)
            .min_width(w)
            .show(ui, |m| {
                for (idx, (backdrop, title)) in [(false, "Layer"), (true, "Backdrop")]
                    .into_iter()
                    .enumerate()
                {
                    if idx > 0 {
                        m.separator();
                    }
                    m.section(title);
                    for k in FilterKind::ALL {
                        let on = backdrop == slot.0 && k == f.kind;
                        if m.option(on, name(k)) && !on {
                            chosen = Some((backdrop, k));
                        }
                    }
                }
            });
        if visibility(ui, f.visible) {
            apply(ed, "filters", ids, |n| {
                if let Some(x) = list_mut(n, slot.0).get_mut(slot.1) {
                    x.visible = !x.visible;
                }
            });
        }
        if add_remove(ui, false, "Remove filter") {
            apply(ed, "filters", ids, |n| {
                let l = list_mut(n, slot.0);
                if slot.1 < l.len() {
                    l.remove(slot.1);
                }
            });
        }
    });
    if let Some((backdrop, kind)) = chosen {
        apply(ed, "filters", ids, |n| retarget(n, slot, backdrop, kind));
    }
    grid_row(ui, |ui| {
        let [w, _] = split_cols::<2>(ui.available_width());
        if let Some(v) = num_input(
            ui,
            ed,
            "Value",
            unit(f.kind),
            f.value,
            if f.kind == FilterKind::HueRotate {
                1.0
            } else {
                0.5
            },
            range(f.kind),
            w,
        ) {
            set(ed, &|x| x.value = normalize(x.kind, v));
        }
    });
}

trait LowerIf {
    fn to_lowercase_if(&self, on: bool) -> String;
}

impl LowerIf for str {
    fn to_lowercase_if(&self, on: bool) -> String {
        if on {
            self.to_lowercase()
        } else {
            self.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Rect;
    use crate::model::NodeKind;

    fn node() -> Node {
        Node::new(NodeId(1), NodeKind::Rect, Rect::new(0.0, 0.0, 10.0, 10.0))
    }

    #[test]
    fn plus_adds_blur_4px() {
        let mut n = node();
        add_default(&mut n);
        assert_eq!(n.style.filters.len(), 1);
        assert_eq!(n.style.filters[0].kind, FilterKind::Blur);
        assert_eq!(n.style.filters[0].value, 4.0);
        assert!(n.style.filters[0].visible);
    }

    #[test]
    fn ranges_match_paper() {
        assert_eq!(normalize(FilterKind::Grayscale, 140.0), 100.0);
        assert_eq!(normalize(FilterKind::Sepia, -5.0), 0.0);
        assert_eq!(normalize(FilterKind::Blur, -2.0), 0.0);
        assert_eq!(normalize(FilterKind::Brightness, 300.0), 300.0);
        assert_eq!(normalize(FilterKind::HueRotate, 450.0), 90.0);
        assert_eq!(normalize(FilterKind::HueRotate, -90.0), 270.0);
    }

    #[test]
    fn switching_target_moves_the_filter_and_resets_the_value() {
        let mut n = node();
        add_default(&mut n);
        retarget(&mut n, (false, 0), true, FilterKind::Blur);
        assert!(n.style.filters.is_empty());
        assert_eq!(n.style.backdrop_filters[0].value, 4.0);
        retarget(&mut n, (true, 0), true, FilterKind::Sepia);
        assert_eq!(n.style.backdrop_filters[0].kind, FilterKind::Sepia);
        assert_eq!(n.style.backdrop_filters[0].value, 100.0);
    }
}
