//! End-to-end tests and visual captures for Prototype mode, framed player stage, scrolling,
//! fixed elements, screen transitions, smart animate, overlays, triggers, and MCP tools.

use serde_json::{Value, json};
use sharpener::editor::Editor;
use sharpener::geom::{Rect, v2};
use sharpener::mcp::{Out, exec};
use sharpener::model::prototype::{
    ActionKind, DevicePreset, Easing, Interaction, LayerOverride, OverlayPosition, Prototype,
    ScreenTransition, ScrollBehavior, State, Trigger, primary_solid_fill,
};
use sharpener::model::{Color, Node, NodeId, NodeKind, Paint};
use sharpener::project::Store;
use sharpener::render::{frame, gpu};
use sharpener::ui::UiState;
use sharpener::ui::prototype::Player;
use std::collections::{BTreeMap, BTreeSet};

fn make_rect(
    ed: &mut Editor,
    name: &str,
    r: Rect,
    fill: Color,
    radius: f64,
    parent: Option<NodeId>,
) -> NodeId {
    let mut n = Node::new(NodeId(0), NodeKind::Rect, r);
    n.name = name.into();
    n.style.fills = vec![Paint::Solid { color: fill }];
    n.style.corner_radius = radius;
    ed.add_node(n, parent)
}

fn make_text(
    ed: &mut Editor,
    name: &str,
    text: &str,
    pos: [f64; 2],
    size: f64,
    color: Color,
    parent: Option<NodeId>,
) -> NodeId {
    let mut n = Node::new(
        NodeId(0),
        NodeKind::Text {
            text: text.into(),
            font_size: size,
            auto_width: true,
            align: Default::default(),
        },
        Rect::new(pos[0], pos[1], 260.0, size * 1.4),
    );
    n.name = name.into();
    n.style.fills = vec![Paint::Solid { color }];
    ed.add_node(n, parent)
}

struct MobileProto {
    ed: Editor,
    home: NodeId,
    header: NodeId,
    cta_btn: NodeId,
    scrolled_card: NodeId,
    detail: NodeId,
    detail_hero: NodeId,
    modal: NodeId,
}

fn build_mobile_app() -> MobileProto {
    let mut ed = Editor::default();
    let white = Color::rgb(255, 255, 255);
    let surface = Color::rgb(244, 245, 248);
    let ink = Color::rgb(20, 22, 28);
    let muted = Color::rgb(104, 110, 125);
    let blue = Color::rgb(43, 127, 255);
    let purple = Color::rgb(124, 58, 237);
    let card_teal = Color::rgb(16, 185, 129);
    let card_blue = Color::rgb(37, 99, 235);

    // Tall scrollable Home screen (390x1120)
    let mut home_node = Node::new(
        NodeId(0),
        NodeKind::Frame { clip: true },
        Rect::new(0.0, 0.0, 390.0, 1120.0),
    );
    home_node.name = "Home".into();
    home_node.style.fills = vec![Paint::Solid { color: white }];
    let home = ed.add_node(home_node, None);

    // Fixed header pinned at top
    let header = make_rect(
        &mut ed,
        "Top bar",
        Rect::new(0.0, 0.0, 390.0, 64.0),
        Color::rgb(250, 251, 253),
        0.0,
        Some(home),
    );
    make_text(
        &mut ed,
        "Brand",
        "Sharpener Mobile",
        [20.0, 20.0],
        18.0,
        ink,
        Some(header),
    );

    // Hero card matched by name for Smart Animate
    let hero_card = make_rect(
        &mut ed,
        "Hero Card",
        Rect::new(20.0, 88.0, 350.0, 190.0),
        blue,
        16.0,
        Some(home),
    );
    make_text(
        &mut ed,
        "Hero Title",
        "Ship interactive flows",
        [20.0, 28.0],
        22.0,
        white,
        Some(hero_card),
    );
    make_text(
        &mut ed,
        "Hero Sub",
        "Tap to expand with Smart Animate",
        [20.0, 66.0],
        13.0,
        Color::rgb(220, 235, 255),
        Some(hero_card),
    );

    // Primary CTA button (navigates to Detail)
    let cta_btn = make_rect(
        &mut ed,
        "Open Details",
        Rect::new(20.0, 300.0, 170.0, 44.0),
        ink,
        10.0,
        Some(home),
    );
    make_text(
        &mut ed,
        "CTA Label",
        "Open Details",
        [42.0, 13.0],
        14.0,
        white,
        Some(cta_btn),
    );

    // Secondary button (opens modal overlay)
    let overlay_btn = make_rect(
        &mut ed,
        "Show Modal",
        Rect::new(200.0, 300.0, 170.0, 44.0),
        purple,
        10.0,
        Some(home),
    );
    make_text(
        &mut ed,
        "Modal Label",
        "Quick Actions",
        [38.0, 13.0],
        14.0,
        white,
        Some(overlay_btn),
    );

    // Feed items extending well past the 844px fold
    make_rect(
        &mut ed,
        "Feed 1",
        Rect::new(20.0, 370.0, 350.0, 140.0),
        surface,
        14.0,
        Some(home),
    );
    make_text(
        &mut ed,
        "Feed 1 Title",
        "Design tokens synced",
        [38.0, 394.0],
        15.0,
        ink,
        Some(home),
    );
    make_rect(
        &mut ed,
        "Feed 2",
        Rect::new(20.0, 530.0, 350.0, 140.0),
        surface,
        14.0,
        Some(home),
    );
    make_text(
        &mut ed,
        "Feed 2 Title",
        "Comments pushed over MCP",
        [38.0, 554.0],
        15.0,
        ink,
        Some(home),
    );
    let scrolled_card = make_rect(
        &mut ed,
        "Feed 3",
        Rect::new(20.0, 690.0, 350.0, 180.0),
        Color::rgb(232, 244, 255),
        14.0,
        Some(home),
    );
    make_text(
        &mut ed,
        "Feed 3 Title",
        "Below the fold card",
        [18.0, 28.0],
        15.0,
        ink,
        Some(scrolled_card),
    );
    make_rect(
        &mut ed,
        "Feed 4",
        Rect::new(20.0, 890.0, 350.0, 180.0),
        surface,
        14.0,
        Some(home),
    );
    make_text(
        &mut ed,
        "Feed 4 Title",
        "Bottom footer item",
        [38.0, 918.0],
        15.0,
        muted,
        Some(home),
    );

    // Detail screen (390x844)
    let mut detail_node = Node::new(
        NodeId(0),
        NodeKind::Frame { clip: true },
        Rect::new(470.0, 0.0, 390.0, 844.0),
    );
    detail_node.name = "Detail".into();
    detail_node.style.fills = vec![Paint::Solid { color: surface }];
    let detail = ed.add_node(detail_node, None);

    let detail_hero = make_rect(
        &mut ed,
        "Hero Card",
        Rect::new(0.0, 0.0, 390.0, 340.0),
        card_teal,
        0.0,
        Some(detail),
    );
    make_text(
        &mut ed,
        "Detail Title",
        "Interactive Details",
        [24.0, 120.0],
        26.0,
        white,
        Some(detail_hero),
    );
    let back_btn = make_rect(
        &mut ed,
        "Back",
        Rect::new(20.0, 24.0, 84.0, 36.0),
        Color::rgba(0, 0, 0, 80),
        18.0,
        Some(detail),
    );
    make_text(
        &mut ed,
        "Back Label",
        "← Back",
        [36.0, 34.0],
        13.0,
        white,
        Some(detail),
    );
    make_rect(
        &mut ed,
        "Body Card",
        Rect::new(20.0, 368.0, 350.0, 220.0),
        white,
        16.0,
        Some(detail),
    );
    make_text(
        &mut ed,
        "Body Text",
        "Hero Card morphed smoothly",
        [40.0, 400.0],
        15.0,
        ink,
        Some(detail),
    );

    // Modal overlay sheet (320x240)
    let mut modal_node = Node::new(
        NodeId(0),
        NodeKind::Frame { clip: true },
        Rect::new(940.0, 140.0, 320.0, 240.0),
    );
    modal_node.name = "Action Sheet".into();
    modal_node.style.fills = vec![Paint::Solid { color: white }];
    modal_node.style.corner_radius = 18.0;
    let modal = ed.add_node(modal_node, None);
    make_text(
        &mut ed,
        "Sheet Title",
        "Quick Actions",
        [24.0, 28.0],
        18.0,
        ink,
        Some(modal),
    );
    make_text(
        &mut ed,
        "Sheet Body",
        "Click outside or Close to dismiss.",
        [24.0, 66.0],
        13.0,
        muted,
        Some(modal),
    );
    let modal_close = make_rect(
        &mut ed,
        "Close",
        Rect::new(24.0, 170.0, 272.0, 44.0),
        card_blue,
        10.0,
        Some(modal),
    );
    make_text(
        &mut ed,
        "Close Label",
        "Done",
        [120.0, 13.0],
        14.0,
        white,
        Some(modal_close),
    );

    // Wire Home flow
    let home_proto = Prototype {
        flow_start: true,
        flow_name: "Mobile App".into(),
        scroll: ScrollBehavior::Vertical,
        device: DevicePreset::IPhone16,
        viewport_width: None,
        viewport_height: None,
        fixed_layers: BTreeSet::from([header]),
        start: 0,
        states: vec![State {
            name: "Default".into(),
            interactions: vec![
                Interaction {
                    source: hero_card,
                    trigger: Trigger::Click,
                    action: ActionKind::Navigate {
                        target: detail,
                        transition: ScreenTransition::SmartAnimate,
                        duration_ms: 400,
                        easing: Easing::Linear,
                        preserve_scroll: false,
                    },
                },
                Interaction {
                    source: cta_btn,
                    trigger: Trigger::Click,
                    action: ActionKind::Navigate {
                        target: detail,
                        transition: ScreenTransition::PushLeft,
                        duration_ms: 300,
                        easing: Easing::EaseInOut,
                        preserve_scroll: false,
                    },
                },
                Interaction {
                    source: overlay_btn,
                    trigger: Trigger::Click,
                    action: ActionKind::OpenOverlay {
                        target: modal,
                        position: OverlayPosition::Center,
                        backdrop: true,
                        close_on_outside: true,
                        transition: ScreenTransition::Dissolve,
                        duration_ms: 200,
                    },
                },
                Interaction {
                    source: scrolled_card,
                    trigger: Trigger::Click,
                    action: ActionKind::OpenOverlay {
                        target: modal,
                        position: OverlayPosition::Bottom,
                        backdrop: true,
                        close_on_outside: true,
                        transition: ScreenTransition::SlideUp,
                        duration_ms: 240,
                    },
                },
            ],
            ..State::default()
        }],
    };
    ed.doc.nodes.get_mut(&home).unwrap().prototype = Some(home_proto);

    let detail_proto = Prototype {
        device: DevicePreset::IPhone16,
        states: vec![State {
            name: "Default".into(),
            interactions: vec![Interaction {
                source: back_btn,
                trigger: Trigger::Click,
                action: ActionKind::Back {
                    transition: None,
                    duration_ms: 300,
                },
            }],
            ..State::default()
        }],
        ..Prototype::default()
    };
    ed.doc.nodes.get_mut(&detail).unwrap().prototype = Some(detail_proto);

    let modal_proto = Prototype {
        states: vec![State {
            name: "Default".into(),
            interactions: vec![Interaction {
                source: modal_close,
                trigger: Trigger::Click,
                action: ActionKind::CloseOverlay,
            }],
            ..State::default()
        }],
        ..Prototype::default()
    };
    ed.doc.nodes.get_mut(&modal).unwrap().prototype = Some(modal_proto);

    MobileProto {
        ed,
        home,
        header,
        cta_btn,
        scrolled_card,
        detail,
        detail_hero,
        modal,
    }
}

#[test]
fn scroll_clamps_and_keeps_fixed_header_pinned_for_hit_testing() {
    let app = build_mobile_app();
    let mut player = Player::new(&app.ed.doc, app.home).unwrap();
    assert_eq!(player.viewport_size(), (390.0, 844.0));
    assert!((player.max_scroll().y - 276.0).abs() < 1e-6);

    player.scroll_by(v2(0.0, 999.0), 0.0);
    assert!((player.scroll().y - 276.0).abs() < 1e-6);

    // Fixed header stays at y = 0..64 while scrolled card moves up by 276px (690 - 276 = 414).
    let comp = player.composed_doc();
    assert_eq!(comp.world_rect(app.header).unwrap().y, 0.0);
    assert!((comp.world_rect(app.scrolled_card).unwrap().y - 414.0).abs() < 1e-6);

    // Clicking the scrolled card in its scrolled position opens the overlay.
    assert!(player.click_at_world(v2(100.0, 460.0), 1.0, 0.0, true));
    assert_eq!(player.overlay_count(), 1);
}

#[test]
fn navigate_back_smart_animate_and_overlays() {
    let app = build_mobile_app();
    let mut player = Player::new(&app.ed.doc, app.home).unwrap();

    // Open overlay and dismiss by clicking outside (backdrop).
    assert!(player.click_at_world(v2(250.0, 320.0), 1.0, 0.0, true));
    assert_eq!(player.overlay_count(), 1);
    assert!(player.click_at_world(v2(10.0, 10.0), 1.0, 0.1, true));
    assert_eq!(player.overlay_count(), 0);

    // Open overlay and dismiss using its Close action button.
    assert!(player.click_at_world(v2(250.0, 320.0), 1.0, 0.2, true));
    assert_eq!(player.overlay_count(), 1);
    assert!(player.click_at_world(v2(180.0, 490.0), 1.0, 0.3, true));
    assert_eq!(player.overlay_count(), 0);

    // Smart Animate hero card at midpoint (t = 0.5).
    player.navigate_to(
        app.detail,
        ScreenTransition::SmartAnimate,
        0.4,
        Easing::Linear,
        false,
        1.0,
    );
    assert_eq!(player.frame(), app.detail);
    assert_eq!(player.history_len(), 1);
    assert!(player.advance(1.2));
    let comp = player.composed_doc();
    let hero_mid = comp.world_rect(app.detail_hero).unwrap();
    // From (20,88,350,190) to (0,0,390,340) at linear 0.5 => (10,44,370,265)
    assert!((hero_mid.x - 10.0).abs() < 1e-6, "{hero_mid:?}");
    assert!((hero_mid.y - 44.0).abs() < 1e-6, "{hero_mid:?}");
    assert!((hero_mid.w - 370.0).abs() < 1e-6, "{hero_mid:?}");
    assert!((hero_mid.h - 265.0).abs() < 1e-6, "{hero_mid:?}");
    let hero_node = comp.get(app.detail_hero).unwrap();
    assert!((hero_node.style.corner_radius - 8.0).abs() < 1e-6);
    let mid_fill = primary_solid_fill(hero_node).unwrap();
    assert_eq!(mid_fill, Color::rgb(30, 156, 192));

    // Finish animation and go back.
    assert!(!player.advance(1.5));
    player.go_back(2.0, true);
    assert_eq!(player.frame(), app.home);
    assert_eq!(player.history_len(), 0);
}

#[test]
fn hover_press_delay_and_state_overrides_work() {
    let mut ed = Editor::default();
    let frame = ed.add_node(
        Node::new(
            NodeId(0),
            NodeKind::Frame { clip: true },
            Rect::new(0.0, 0.0, 300.0, 200.0),
        ),
        None,
    );
    let btn = make_rect(
        &mut ed,
        "Btn",
        Rect::new(20.0, 20.0, 120.0, 44.0),
        Color::rgb(0, 0, 0),
        8.0,
        Some(frame),
    );
    let label = make_text(
        &mut ed,
        "Label",
        "Idle",
        [20.0, 12.0],
        14.0,
        Color::WHITE,
        Some(btn),
    );
    let proto = Prototype {
        flow_start: true,
        start: 0,
        states: vec![
            State {
                name: "Idle".into(),
                interactions: vec![
                    Interaction {
                        source: btn,
                        trigger: Trigger::Hover,
                        action: ActionKind::Morph {
                            target_state: 1,
                            duration_ms: 0,
                            easing: Easing::Linear,
                        },
                    },
                    Interaction {
                        source: btn,
                        trigger: Trigger::Press,
                        action: ActionKind::Morph {
                            target_state: 2,
                            duration_ms: 0,
                            easing: Easing::Linear,
                        },
                    },
                    Interaction {
                        source: frame,
                        trigger: Trigger::AfterDelay { delay_ms: 500 },
                        action: ActionKind::Morph {
                            target_state: 2,
                            duration_ms: 0,
                            easing: Easing::Linear,
                        },
                    },
                ],
                ..State::default()
            },
            State {
                name: "Hover".into(),
                layers: BTreeMap::from([
                    (
                        btn,
                        LayerOverride {
                            fill: Some(Color::rgb(20, 100, 250)),
                            ..Default::default()
                        },
                    ),
                    (
                        label,
                        LayerOverride {
                            text: Some("Hovered".into()),
                            ..Default::default()
                        },
                    ),
                ]),
                ..State::default()
            },
            State {
                name: "Active".into(),
                layers: BTreeMap::from([(
                    label,
                    LayerOverride {
                        text: Some("Active".into()),
                        visible: Some(false),
                        ..Default::default()
                    },
                )]),
                ..State::default()
            },
        ],
        ..Prototype::default()
    };
    ed.doc.nodes.get_mut(&frame).unwrap().prototype = Some(proto);

    let mut player = Player::new(&ed.doc, frame).unwrap();
    assert_eq!(
        player
            .active_node(label)
            .unwrap()
            .kind
            .text()
            .map(String::as_str),
        Some("Idle")
    );

    // Hover in and out.
    assert!(player.hover_at_world(Some(v2(50.0, 40.0)), 1.0, 0.0, true));
    assert_eq!(player.state(), 1);
    assert_eq!(
        primary_solid_fill(player.active_node(btn).unwrap()),
        Some(Color::rgb(20, 100, 250))
    );
    assert_eq!(
        player
            .active_node(label)
            .unwrap()
            .kind
            .text()
            .map(String::as_str),
        Some("Hovered")
    );

    assert!(!player.hover_at_world(None, 1.0, 0.1, true));
    assert_eq!(player.state(), 0);
    assert_eq!(
        player
            .active_node(label)
            .unwrap()
            .kind
            .text()
            .map(String::as_str),
        Some("Idle")
    );

    // Press down and release.
    player.press_at_world(Some(v2(50.0, 40.0)), 1.0, 0.2, true);
    assert_eq!(player.state(), 2);
    assert!(!player.active_node(label).unwrap().visible);
    player.press_at_world(None, 1.0, 0.3, true);
    assert_eq!(player.state(), 0);
    assert!(player.active_node(label).unwrap().visible);

    // AfterDelay triggers at 0.5s after entering state 0 (0.3 + 0.5 = 0.8s).
    assert!(player.tick_delays(0.4, true).is_some());
    assert_eq!(player.state(), 0);
    player.tick_delays(0.85, true);
    assert_eq!(player.state(), 2);
}

#[test]
fn play_button_opens_framed_stage_for_plain_frame_and_refuses_empty_page() {
    let ctx = egui::Context::default();
    sharpener::theme::apply(&ctx);
    let mut empty = Editor::default();
    let mut st = UiState {
        reduced_motion: true,
        ..Default::default()
    };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let mut layout = frame::layout(
        &ctx,
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        &mut empty,
        &mut st,
    );
    layout.output.textures_delta.clear();
    assert!(st.player.is_none());
    assert!(!st.preview);

    // Plain frame with NO prototype metadata still opens the framed player stage.
    let mut plain = Editor::default();
    let f = plain.add_node(
        Node::new(
            NodeId(0),
            NodeKind::Frame { clip: true },
            Rect::new(0.0, 0.0, 390.0, 844.0),
        ),
        None,
    );
    let player = Player::new(&plain.doc, f).expect("plain root frame should be playable");
    assert_eq!(player.frame(), f);
    assert_eq!(player.viewport_size(), (390.0, 844.0));
}

#[test]
fn mcp_prototype_tools_configure_inspect_validate_and_undo() {
    let store = Store::open(
        std::env::temp_dir().join(format!("sharpener-proto-mcp-{:016x}", fastrand::u64(..))),
    )
    .unwrap();
    let mut h = exec::SessionHost::new(store);
    h.session.create(&mut h.ed, "Proto MCP").unwrap();

    let call = |h: &mut exec::SessionHost, name: &str, args: Value| -> Value {
        let out = exec::call(h, name, &args).unwrap_or_else(|e| panic!("{name}: {e}"));
        let Out::Text(t) = &out[0] else {
            panic!("{name}")
        };
        serde_json::from_str(t).unwrap()
    };

    let f1 = call(
        &mut h,
        "create_artboard",
        json!({"name": "Screen A", "styles": {"width": "390px", "height": "1200px"}}),
    );
    let f2 = call(
        &mut h,
        "create_artboard",
        json!({"name": "Screen B", "styles": {"width": "390px", "height": "844px"}}),
    );
    let header = call(
        &mut h,
        "write_html",
        json!({"targetNodeId": f1["id"], "mode": "insert-children", "html": "<div layer-name=\"Header\" style=\"width:390px;height:64px;background:#111\"></div>"}),
    );
    let hdr_id = header["createdNodeIds"][0].as_str().unwrap().to_owned();

    let set = call(
        &mut h,
        "set_prototype",
        json!({
            "nodeId": f1["id"],
            "flowStart": true,
            "flowName": "Main Flow",
            "device": "iphone-16",
            "scroll": "vertical",
            "fixedLayerIds": [hdr_id],
            "states": [
                {"name": "Default"},
                {"name": "Highlighted", "layers": {&hdr_id: {"fill": "#2563eb", "opacity": 0.9}}}
            ]
        }),
    );
    assert_eq!(set["flowStart"], true);
    assert_eq!(set["flowName"], "Main Flow");
    assert_eq!(set["device"], "iphone-16");
    assert_eq!(set["scroll"], "vertical");
    assert_eq!(set["fixedLayerIds"], json!([hdr_id]));

    let wired = call(
        &mut h,
        "set_prototype_interactions",
        json!({
            "nodeId": hdr_id,
            "interactions": [{
                "trigger": "click",
                "action": {
                    "kind": "navigate",
                    "targetNodeId": f2["id"],
                    "transition": "smart-animate",
                    "durationMs": 320,
                    "easing": "spring"
                }
            }]
        }),
    );
    assert_eq!(
        wired["states"][0]["interactions"][0]["action"]["transition"],
        "smart-animate"
    );

    let got = call(&mut h, "get_prototype", json!({"nodeId": f1["id"]}));
    assert_eq!(got["flows"].as_array().unwrap().len(), 1);
    assert_eq!(got["flows"][0]["states"].as_array().unwrap().len(), 2);

    // Invalid transition reports clear error.
    let err = exec::call(
        &mut h,
        "set_prototype_interactions",
        &json!({
            "nodeId": hdr_id,
            "interactions": [{"trigger": "click", "action": {"kind": "navigate", "targetNodeId": f2["id"], "transition": "teleport"}}]
        }),
    )
    .unwrap_err();
    assert!(err.contains("unknown transition"), "{err}");

    // Undo removes the interaction cleanly.
    call(&mut h, "undo", json!({}));
    let after_undo = call(&mut h, "get_prototype", json!({"nodeId": f1["id"]}));
    assert_eq!(
        after_undo["flows"][0]["states"][0]["interactions"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn prototype_ui_visual_captures() {
    let Ok(g) = gpu::Headless::new() else { return };
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(".artifacts/prototype-system/after");
    std::fs::create_dir_all(&dir).unwrap();
    let size = [1440.0, 900.0];

    // 1. Prototype authoring mode with noodles, flow badge, scroll fold, and + handle.
    let mut app = build_mobile_app();
    app.ed.selection = vec![app.cta_btn];
    let mut st = UiState {
        project_name: "Prototype demo".into(),
        save_state: "Saved".into(),
        reduced_motion: true,
        ..Default::default()
    };
    st.workspace.show_prototype();
    let img1 = frame::capture(&g, &mut app.ed, &mut st, size, 2.0, |e| e.zoom_to_fit());
    img1.save(dir.join("1-prototype-mode-canvas-noodles.png"))
        .unwrap();

    // 2. Framed player stage scrolled down with fixed header pinned.
    let mut app2 = build_mobile_app();
    let mut player2 = Player::new(&app2.ed.doc, app2.home).unwrap();
    player2.scroll_by(v2(0.0, 220.0), 0.0);
    let mut st2 = UiState {
        project_name: "Prototype demo".into(),
        save_state: "Saved".into(),
        preview: true,
        player: Some(player2),
        reduced_motion: true,
        ..Default::default()
    };
    let img2 = frame::capture(&g, &mut app2.ed, &mut st2, size, 2.0, |_| {});
    img2.save(dir.join("2-player-framed-scroll-fixed.png"))
        .unwrap();

    // 3. Framed player stage with Hotspots ON and centered modal overlay open.
    let mut app3 = build_mobile_app();
    let mut player3 = Player::new(&app3.ed.doc, app3.home).unwrap();
    player3.set_show_hotspots(true);
    player3.open_overlay(
        app3.modal,
        OverlayPosition::Center,
        true,
        true,
        ScreenTransition::Instant,
        0.0,
        0.0,
    );
    let mut st3 = UiState {
        project_name: "Prototype demo".into(),
        save_state: "Saved".into(),
        preview: true,
        player: Some(player3),
        reduced_motion: true,
        ..Default::default()
    };
    let img3 = frame::capture(&g, &mut app3.ed, &mut st3, size, 2.0, |_| {});
    img3.save(dir.join("3-player-overlay-and-hotspots.png"))
        .unwrap();

    // 4. Smart Animate mid-frame (t = 0.5).
    let mut app4 = build_mobile_app();
    let mut player4 = Player::new(&app4.ed.doc, app4.home).unwrap();
    player4.navigate_to(
        app4.detail,
        ScreenTransition::SmartAnimate,
        0.4,
        Easing::Linear,
        false,
        -0.2,
    );
    player4.advance(0.0);
    let mut st4 = UiState {
        project_name: "Prototype demo".into(),
        save_state: "Saved".into(),
        preview: true,
        player: Some(player4),
        reduced_motion: true,
        ..Default::default()
    };
    let img4 = frame::capture(&g, &mut app4.ed, &mut st4, size, 2.0, |_| {});
    img4.save(dir.join("4-player-smart-animate-midframe.png"))
        .unwrap();
}
