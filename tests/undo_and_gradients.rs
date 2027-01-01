//! Tests for project-level undo/redo (design tokens, page deletion, comments) and
//! interactive on-canvas gradient handles.

mod common;

use common::{ev_drag, gpu, render_canvas};
use serde_json::{Value, json};
use sharpener::comments::{Author, Draft, Status};
use sharpener::editor::{Button, Editor, GradientHandle, InputEvent, Modifiers};
use sharpener::geom::{Rect, v2};
use sharpener::mcp::{Out, exec};
use sharpener::model::{Color, Node, NodeId, NodeKind, Paint, Stop};
use sharpener::project::Store;
use sharpener::session::Session;
use sharpener::tokens::TokenType;
use std::path::PathBuf;

fn temp_store(tag: &str) -> Store {
    Store::open(
        std::env::temp_dir().join(format!("sharpener-undo-{tag}-{:016x}", fastrand::u64(..))),
    )
    .unwrap()
}

fn mcp_call(ed: &mut Editor, store: &Store, tool: &str, args: Value) -> Value {
    let mut host = exec::SessionHost::new(store.clone());
    std::mem::swap(&mut host.ed, ed);
    let res = exec::call(&mut host, tool, &args).unwrap_or_else(|e| panic!("{tool} failed: {e}"));
    std::mem::swap(&mut host.ed, ed);
    let txt = res
        .into_iter()
        .find_map(|o| match o {
            Out::Text(t) => Some(t),
            _ => None,
        })
        .unwrap_or_default();
    serde_json::from_str(&txt).unwrap_or(Value::String(txt))
}

fn fill_of(ed: &Editor, id: NodeId) -> Color {
    ed.doc.get(id).unwrap().style.fill().unwrap()
}

fn add_rect(ed: &mut Editor, x: f64, y: f64, w: f64, h: f64) -> NodeId {
    ed.add_node(
        Node::new(NodeId(0), NodeKind::Rect, Rect::new(x, y, w, h)),
        None,
    )
}

#[test]
fn token_create_update_rename_and_delete_undo_across_pages() {
    let store = temp_store("tokens");
    let mut ed = Editor::default();
    let r1 = add_rect(&mut ed, 10.0, 10.0, 80.0, 60.0);
    let p2 = ed.add_page();
    assert_eq!(p2, 1);
    let r2 = add_rect(&mut ed, 20.0, 20.0, 80.0, 60.0);

    // Create --brand and link both pages to it.
    mcp_call(
        &mut ed,
        &store,
        "create_tokens",
        json!({"tokens": [{"type": "color", "name": "--brand", "value": "#3366ff"}]}),
    );
    assert!(ed.tokens.get("--brand").is_some());
    ed.switch_page(0);
    sharpener::mcp::tokens::link(&mut ed, &[r1], "backgroundColor", "--brand").unwrap();
    ed.switch_page(1);
    sharpener::mcp::tokens::link(&mut ed, &[r2], "backgroundColor", "--brand").unwrap();
    assert_eq!(fill_of(&ed, r2), Color::rgb(0x33, 0x66, 0xff));

    // Update token value across both pages.
    mcp_call(
        &mut ed,
        &store,
        "set_tokens",
        json!({"tokens": [{"name": "--brand", "value": "#ff4422"}]}),
    );
    assert_eq!(fill_of(&ed, r2), Color::rgb(0xff, 0x44, 0x22));
    assert_eq!(
        ed.page_doc(0).get(r1).unwrap().style.fill().unwrap(),
        Color::rgb(0xff, 0x44, 0x22)
    );

    // Interleave a regular layer move on page 2.
    ed.edit("Move rect", |tx| {
        tx.node_mut(r2).unwrap().rect.x = 120.0;
    });

    // Rename and delete token.
    mcp_call(
        &mut ed,
        &store,
        "set_tokens",
        json!({"tokens": [{"name": "--brand", "newName": "--accent"}]}),
    );
    assert!(ed.tokens.get("--accent").is_some());
    assert!(ed.tokens.get("--brand").is_none());
    mcp_call(
        &mut ed,
        &store,
        "set_tokens",
        json!({"tokens": [{"name": "--accent", "delete": true}]}),
    );
    assert!(ed.tokens.get("--accent").is_none());

    // Undo delete -> restores --accent and links.
    ed.undo();
    assert!(ed.tokens.get("--accent").is_some());
    assert_eq!(
        ed.doc.get(r2).unwrap().tokens["backgroundColor"].raw,
        "var(--accent)"
    );

    // Undo rename -> restores --brand and links.
    ed.undo();
    assert!(ed.tokens.get("--brand").is_some());
    assert!(ed.tokens.get("--accent").is_none());
    assert_eq!(
        ed.doc.get(r2).unwrap().tokens["backgroundColor"].raw,
        "var(--brand)"
    );

    // Undo move -> restores x = 20.0 while keeping --brand at #ff4422.
    ed.undo();
    assert_eq!(ed.doc.get(r2).unwrap().rect.x, 20.0);
    assert_eq!(ed.tokens.get("--brand").unwrap().value, "#ff4422");

    // Undo token value update -> restores #3366ff on both pages and in ed.tokens.
    ed.undo();
    assert_eq!(ed.tokens.get("--brand").unwrap().value, "#3366ff");
    assert_eq!(fill_of(&ed, r2), Color::rgb(0x33, 0x66, 0xff));
    assert_eq!(
        ed.page_doc(0).get(r1).unwrap().style.fill().unwrap(),
        Color::rgb(0x33, 0x66, 0xff)
    );

    // Redo value update -> reapplies #ff4422 on both pages and in ed.tokens.
    ed.redo();
    assert_eq!(ed.tokens.get("--brand").unwrap().value, "#ff4422");
    assert_eq!(fill_of(&ed, r2), Color::rgb(0xff, 0x44, 0x22));
    assert_eq!(
        ed.page_doc(0).get(r1).unwrap().style.fill().unwrap(),
        Color::rgb(0xff, 0x44, 0x22)
    );
}

#[test]
fn coalesced_and_unused_token_edits_undo_cleanly() {
    let mut ed = Editor::default();
    let r = add_rect(&mut ed, 0.0, 0.0, 40.0, 40.0);
    let before = ed.tokens.clone();
    ed.tokens
        .create(TokenType::Color, "--c", "#111111", "")
        .unwrap();
    ed.record_token_change("Create token", before, &[], None);
    sharpener::mcp::tokens::link(&mut ed, &[r], "backgroundColor", "--c").unwrap();

    // Two coalesced updates collapse into one undo step.
    let before = ed.tokens.clone();
    ed.tokens.set_value("--c", "#222222").unwrap();
    ed.record_token_change("Update token", before, &[], Some("token:--c"));
    let before = ed.tokens.clone();
    ed.tokens.set_value("--c", "#333333").unwrap();
    ed.record_token_change("Update token", before, &[], Some("token:--c"));
    ed.seal_history();

    assert_eq!(ed.tokens.get("--c").unwrap().value, "#333333");
    ed.undo();
    assert_eq!(ed.tokens.get("--c").unwrap().value, "#111111");
    assert_eq!(fill_of(&ed, r), Color::rgb(0x11, 0x11, 0x11));

    // Unused token edit still undoes cleanly.
    let before = ed.tokens.clone();
    ed.tokens
        .create(TokenType::Spacing, "--unused", "8px", "")
        .unwrap();
    ed.record_token_change("Create token", before, &[], None);
    assert!(ed.tokens.get("--unused").is_some());
    ed.undo();
    assert!(ed.tokens.get("--unused").is_none());
}

#[test]
fn deleted_page_undo_restores_page_order_comments_and_persists_after_save() {
    let root = std::env::temp_dir().join(format!("sharpener-undo-page-{:016x}", fastrand::u64(..)));
    let store = Store::open(root.clone()).unwrap();
    let mut sess = Session::new(store.clone());
    let mut ed = Editor::default();
    sess.create(&mut ed, "UndoPages").unwrap();

    add_rect(&mut ed, 1.0, 1.0, 20.0, 20.0);
    ed.add_page();
    let r2 = add_rect(&mut ed, 5.0, 5.0, 30.0, 30.0);
    ed.rename_page(1, "Middle");
    let middle_id = ed.pages[1].id.clone();
    let me = Author::person("u1", "Alex");
    let pin = sharpener::comments::Pin {
        page: middle_id.clone(),
        node: Some(r2),
        point: v2(10.0, 10.0),
    };
    let tid = ed.edit_comments("Add comment", |comments, doc| {
        comments.add_thread(&me, &pin, Draft::text("Keep me"), doc, 100)
    });
    ed.add_page();
    ed.rename_page(2, "End");
    sess.save(&mut ed).unwrap();

    // Delete the middle page and save (which deletes its page file from disk).
    ed.switch_page(1);
    let deleted = ed.delete_page(1).unwrap();
    assert_eq!(deleted, middle_id);
    assert_eq!(ed.pages.len(), 2);
    sess.save(&mut ed).unwrap();
    let proj_dir = sess.project.as_ref().unwrap().dir.clone();
    assert!(
        !sess
            .project
            .as_ref()
            .unwrap()
            .page_path(&middle_id)
            .exists()
    );

    // Undo restores the page at index 1 with its node, comment thread, and marks it dirty.
    ed.undo();
    assert_eq!(ed.pages.len(), 3);
    assert_eq!(ed.pages[1].id, middle_id);
    assert_eq!(ed.pages[1].name, "Middle");
    assert_eq!(ed.active_page, 1);
    assert!(ed.doc.get(r2).is_some());
    assert!(ed.comments.thread(&tid).is_some());
    assert!(ed.dirty_pages().contains(&1));

    // Saving writes the restored page file back to disk.
    sess.save(&mut ed).unwrap();
    assert!(
        sess.project
            .as_ref()
            .unwrap()
            .page_path(&middle_id)
            .exists()
    );

    // Redo deletes the page again.
    ed.redo();
    assert_eq!(ed.pages.len(), 2);
    assert!(!ed.pages.iter().any(|p| p.id == middle_id));

    let _ = std::fs::remove_dir_all(proj_dir);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn comment_edits_and_mcp_comment_actions_undo_and_keep_attachments_until_unreferenced() {
    let root = std::env::temp_dir().join(format!(
        "sharpener-undo-comments-{:016x}",
        fastrand::u64(..)
    ));
    let store = Store::open(root.clone()).unwrap();
    let mut sess = Session::new(store.clone());
    let mut ed = Editor::default();
    sess.create(&mut ed, "UndoComments").unwrap();
    let proj_dir = sess.project.as_ref().unwrap().dir.clone();

    let src_file = root.join("note.txt");
    std::fs::write(&src_file, b"hello attachment").unwrap();
    let att = sharpener::comments::attach(&proj_dir, &src_file).unwrap();
    let att_path = proj_dir.join(&att.file);
    assert!(att_path.exists());

    let me = Author::person("u1", "Alex");
    let pin = sharpener::comments::Pin {
        page: ed.active_page_id().to_string(),
        node: None,
        point: v2(10.0, 20.0),
    };
    let tid = ed.edit_comments("Add comment", |comments, doc| {
        let mut draft = Draft::text("First");
        draft.attachments.push(att.clone());
        comments.add_thread(&me, &pin, draft, doc, 10)
    });

    // Reply, react, and resolve through MCP tools.
    mcp_call(
        &mut ed,
        &store,
        "reply_to_comment_thread",
        json!({"commentThreadId": tid, "text": "On it"}),
    );
    mcp_call(
        &mut ed,
        &store,
        "set_comment_reaction",
        json!({"commentThreadId": tid, "emoji": "✅", "on": true}),
    );
    mcp_call(
        &mut ed,
        &store,
        "set_comment_thread_status",
        json!({"commentThreadId": tid, "status": "resolved"}),
    );
    assert_eq!(ed.comments.thread(&tid).unwrap().status, Status::Resolved);

    // Delete thread and save: attachment must stay on disk while undo can restore it.
    ed.edit_comments("Delete comment thread", |comments, _| {
        comments.delete_thread(&tid).unwrap()
    });
    assert!(ed.comments.thread(&tid).is_none());
    assert!(ed.referenced_attachment_files().contains(&att.file));
    sess.save(&mut ed).unwrap();
    assert!(att_path.exists());

    // Undo delete -> thread and attachment return.
    ed.undo();
    assert_eq!(ed.comments.thread(&tid).unwrap().status, Status::Resolved);
    // Undo resolve -> reopened.
    ed.undo();
    assert_eq!(ed.comments.thread(&tid).unwrap().status, Status::Open);
    // Undo react -> cleared.
    ed.undo();
    assert!(
        ed.comments.thread(&tid).unwrap().messages[0]
            .reactions
            .is_empty()
    );
    // Undo reply -> single message remains.
    ed.undo();
    assert_eq!(ed.comments.thread(&tid).unwrap().messages.len(), 1);
    // Undo post -> thread removed.
    ed.undo();
    assert!(ed.comments.thread(&tid).is_none());
    // Redo post -> thread restored.
    ed.redo();
    assert!(ed.comments.thread(&tid).is_some());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn linear_and_radial_gradient_handles_drag_snap_insert_and_undo() {
    // Linear gradient tests.
    let mut ed = common::editor(640.0, 480.0);
    let mut n = Node::new(
        NodeId(0),
        NodeKind::Rect,
        Rect::new(120.0, 100.0, 320.0, 200.0),
    );
    n.style.fills = vec![Paint::Linear {
        stops: vec![
            Stop {
                pos: 0.0,
                color: Color::rgb(0x25, 0x63, 0xeb),
            },
            Stop {
                pos: 0.5,
                color: Color::rgb(0x7c, 0x3a, 0xed),
            },
            Stop {
                pos: 1.0,
                color: Color::rgb(0xec, 0x48, 0x99),
            },
        ],
        from: v2(0.15, 0.5),
        to: v2(0.85, 0.5),
    }];
    let id = ed.add_node(n, None);
    ed.select(vec![id]);

    let (_, fill_idx, wr) = ed.active_gradient().expect("active linear gradient");
    let pos_of = |ed: &Editor, h: GradientHandle| {
        ed.gradient_handle_positions(id, fill_idx, wr)
            .into_iter()
            .find(|(k, _, _)| *k == h)
            .unwrap()
            .1
    };

    // Drag LinearTo with Shift held -> snaps angle to 15-degree increments.
    let to0 = pos_of(&ed, GradientHandle::LinearTo);
    let target = to0 + v2(-40.0, 80.0);
    ed.handle(InputEvent::Modifiers(Modifiers {
        shift: true,
        ..Modifiers::NONE
    }));
    ev_drag(&mut ed, to0, target, 0.0, true);
    ed.handle(InputEvent::Modifiers(Modifiers::NONE));
    if let Paint::Linear { from, to, .. } = &ed.doc.get(id).unwrap().style.fills[fill_idx] {
        let p0 = v2(wr.x + from.x * wr.w, wr.y + from.y * wr.h);
        let p1 = v2(wr.x + to.x * wr.w, wr.y + to.y * wr.h);
        let deg = (p1.y - p0.y).atan2(p1.x - p0.x).to_degrees();
        let rem = (deg / 15.0).round() * 15.0 - deg;
        assert!(rem.abs() < 0.01, "expected 15deg snap, got {deg}");
    } else {
        panic!("expected linear gradient");
    }

    // Undo restores horizontal gradient.
    ed.undo();
    if let Paint::Linear { from, to, .. } = &ed.doc.get(id).unwrap().style.fills[fill_idx] {
        assert!((from.x - 0.15).abs() < 1e-6 && (to.x - 0.85).abs() < 1e-6);
    }

    // Drag intermediate stop from 0.5 toward 0.75.
    let stop0 = pos_of(&ed, GradientHandle::Stop(1));
    let to_now = pos_of(&ed, GradientHandle::LinearTo);
    let from_now = pos_of(&ed, GradientHandle::LinearFrom);
    let stop_target = from_now + (to_now - from_now) * 0.75;
    ev_drag(&mut ed, stop0, stop_target, 500.0, true);
    if let Paint::Linear { stops, .. } = &ed.doc.get(id).unwrap().style.fills[fill_idx] {
        assert!(
            (stops[1].pos - 0.75).abs() < 0.02,
            "stop pos {}",
            stops[1].pos
        );
    }

    // Double-click along guide segment at t = 0.3 inserts an interpolated stop.
    let dbl_pos = from_now + (to_now - from_now) * 0.3;
    ed.handle(InputEvent::PointerDown {
        pos: dbl_pos,
        button: Button::Primary,
        pressure: None,
        time_ms: 1000.0,
    });
    ed.handle(InputEvent::PointerUp {
        pos: dbl_pos,
        button: Button::Primary,
        time_ms: 1040.0,
    });
    ed.handle(InputEvent::PointerDown {
        pos: dbl_pos,
        button: Button::Primary,
        pressure: None,
        time_ms: 1120.0,
    });
    ed.handle(InputEvent::PointerUp {
        pos: dbl_pos,
        button: Button::Primary,
        time_ms: 1160.0,
    });
    if let Paint::Linear { stops, .. } = &ed.doc.get(id).unwrap().style.fills[fill_idx] {
        assert_eq!(stops.len(), 4);
        assert!((stops[1].pos - 0.3).abs() < 0.02, "stops: {stops:?}");
    }

    // Radial gradient tests.
    let mut r_ed = common::editor(640.0, 480.0);
    let mut rn = Node::new(
        NodeId(0),
        NodeKind::Rect,
        Rect::new(120.0, 100.0, 320.0, 200.0),
    );
    rn.style.fills = vec![Paint::Radial {
        stops: vec![
            Stop {
                pos: 0.0,
                color: Color::rgb(0xfe, 0xf0, 0x8a),
            },
            Stop {
                pos: 1.0,
                color: Color::rgb(0xf9, 0x73, 0x16),
            },
        ],
        center: v2(0.5, 0.5),
        radius: v2(0.35, 0.4),
    }];
    let rid = r_ed.add_node(rn, None);
    r_ed.select(vec![rid]);
    let (_, rfill, rwr) = r_ed.active_gradient().expect("active radial gradient");
    let rpos = |ed: &Editor, h: GradientHandle| {
        ed.gradient_handle_positions(rid, rfill, rwr)
            .into_iter()
            .find(|(k, _, _)| *k == h)
            .unwrap()
            .1
    };

    // Drag RadialEdgeX with Shift -> keeps world radii circular.
    let ex0 = rpos(&r_ed, GradientHandle::RadialEdgeX);
    let ex_to = ex0 + v2(40.0, 0.0);
    r_ed.handle(InputEvent::Modifiers(Modifiers {
        shift: true,
        ..Modifiers::NONE
    }));
    ev_drag(&mut r_ed, ex0, ex_to, 0.0, true);
    r_ed.handle(InputEvent::Modifiers(Modifiers::NONE));
    if let Paint::Radial { radius, .. } = &r_ed.doc.get(rid).unwrap().style.fills[rfill] {
        let rx_world = radius.x * rwr.w;
        let ry_world = radius.y * rwr.h;
        assert!(
            (rx_world - ry_world).abs() < 0.1,
            "expected circular world radii: {rx_world} vs {ry_world}"
        );
    }

    // Drag RadialCenter moves center.
    let c0 = rpos(&r_ed, GradientHandle::RadialCenter);
    ev_drag(&mut r_ed, c0, c0 + v2(-32.0, 20.0), 500.0, true);
    if let Paint::Radial { center, .. } = &r_ed.doc.get(rid).unwrap().style.fills[rfill] {
        assert!((center.x - 0.4).abs() < 0.01 && (center.y - 0.6).abs() < 0.01);
    }

    // Capture headless GPU screenshots of linear and radial gradient handles before/after drag.
    let Some(g) = gpu() else { return };
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".artifacts/undo-and-gradient-handles");
    std::fs::create_dir_all(&dir).unwrap();

    // Linear before and after.
    let mut shot_lin = common::editor(560.0, 380.0);
    let mut ln = Node::new(
        NodeId(0),
        NodeKind::Rect,
        Rect::new(100.0, 90.0, 360.0, 200.0),
    );
    ln.style.fills = vec![Paint::Linear {
        stops: vec![
            Stop {
                pos: 0.0,
                color: Color::rgb(0x25, 0x63, 0xeb),
            },
            Stop {
                pos: 0.5,
                color: Color::rgb(0x7c, 0x3a, 0xed),
            },
            Stop {
                pos: 1.0,
                color: Color::rgb(0xec, 0x48, 0x99),
            },
        ],
        from: v2(0.15, 0.5),
        to: v2(0.85, 0.5),
    }];
    let lid = shot_lin.add_node(ln, None);
    shot_lin.select(vec![lid]);
    render_canvas(g, &shot_lin)
        .save(dir.join("linear-before.png"))
        .unwrap();
    let lwr = shot_lin.doc.world_rect(lid).unwrap();
    let lp1 = shot_lin
        .gradient_handle_positions(lid, 0, lwr)
        .into_iter()
        .find(|(h, _, _)| *h == GradientHandle::LinearTo)
        .unwrap()
        .1;
    ev_drag(&mut shot_lin, lp1, lp1 + v2(-30.0, 70.0), 0.0, true);
    render_canvas(g, &shot_lin)
        .save(dir.join("linear-after.png"))
        .unwrap();

    // Radial before and after.
    let mut shot_rad = common::editor(560.0, 380.0);
    let mut rsn = Node::new(
        NodeId(0),
        NodeKind::Rect,
        Rect::new(100.0, 90.0, 360.0, 200.0),
    );
    rsn.style.fills = vec![Paint::Radial {
        stops: vec![
            Stop {
                pos: 0.0,
                color: Color::rgb(0xfe, 0xf0, 0x8a),
            },
            Stop {
                pos: 0.55,
                color: Color::rgb(0xfb, 0x92, 0x3c),
            },
            Stop {
                pos: 1.0,
                color: Color::rgb(0xe1, 0x1d, 0x48),
            },
        ],
        center: v2(0.5, 0.5),
        radius: v2(0.35, 0.4),
    }];
    let rsid = shot_rad.add_node(rsn, None);
    shot_rad.select(vec![rsid]);
    render_canvas(g, &shot_rad)
        .save(dir.join("radial-before.png"))
        .unwrap();
    let rswr = shot_rad.doc.world_rect(rsid).unwrap();
    let rc0 = shot_rad
        .gradient_handle_positions(rsid, 0, rswr)
        .into_iter()
        .find(|(h, _, _)| *h == GradientHandle::RadialCenter)
        .unwrap()
        .1;
    ev_drag(&mut shot_rad, rc0, rc0 + v2(-50.0, -25.0), 0.0, true);
    render_canvas(g, &shot_rad)
        .save(dir.join("radial-after.png"))
        .unwrap();
}
