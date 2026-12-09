//! Renders the download page's demo video: kainé's portfolio site sketched, designed and
//! extended by an agent in Sharpener, through the app's own UI and renderer.
//!
//!   demo [--dark] OUT_DIR   writes OUT_DIR/demo-light.mp4 (or demo-dark.mp4), a poster frame
//!                           and the chapter start times
//!   demo --probe OUT_DIR    renders a few states and lists the controls in each

mod cursor;
mod encoder;
mod rec;
mod script;

use rec::Rec;
use sketch_rs::project::Store;
use sketch_rs::ui::UiState;
use std::path::PathBuf;

pub const PROJECT: &str = "kainé";

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let probe = args.iter().any(|a| a == "--probe");
    let dark = args.iter().any(|a| a == "--dark");
    args.retain(|a| !a.starts_with("--"));
    let out = PathBuf::from(args.first().cloned().unwrap_or_else(|| "out".into()));
    std::fs::create_dir_all(&out).unwrap();
    let root = std::env::temp_dir().join(format!("sharpener-demo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut h = sketch_rs::mcp::exec::SessionHost::new(Store::open(root.clone()).unwrap());
    h.session.create(&mut h.ed, PROJECT).unwrap();
    let st = UiState {
        native_chrome: true,
        project_name: PROJECT.into(),
        save_state: "Saved".into(),
        options: sketch_rs::options::Options {
            theme: if dark {
                sketch_rs::options::ThemeChoice::Dark
            } else {
                sketch_rs::options::ThemeChoice::Light
            },
        },
        ..Default::default()
    };
    if probe {
        let mut r = Rec::new(h, st, None, 0);
        script::probe(&mut r, &out);
    } else {
        let video = out.join(if dark {
            "demo-dark.mp4"
        } else {
            "demo-light.mp4"
        });
        let mut r = Rec::new(h, st, Some(&video), script::BITRATE);
        script::run(&mut r, &out, dark);
        let secs = r.video_ms() / 1000.0;
        r.finish();
        let bytes = std::fs::metadata(&video).map(|m| m.len()).unwrap_or(0);
        println!(
            "wrote {} ({secs:.1} s, {:.1} MB)",
            video.display(),
            bytes as f64 / 1e6
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}
