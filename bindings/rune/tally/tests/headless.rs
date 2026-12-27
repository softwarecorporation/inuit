use serde_json::{Value, json};
use std::{fs, process::Command};

#[test]
fn wheel_script_rejects_invalid_times_without_panicking() {
    let path = std::env::temp_dir().join(format!("swift-times-{}.json", std::process::id()));
    for (field, value, diagnostic) in [
        ("hold", "-1", "hold"),
        ("t", "-0.01", "\"t\""),
        ("hold", "86401", "hold"),
        ("t", "1e400", "number out of range"),
    ] {
        let script = format!(
            r#"[{{"type":"wheel","x":10,"y":10,"dy":-1}},
                {{"type":"tap","key":"pair","{field}":{value}}}]"#
        );
        fs::write(&path, script).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_tally"))
            .arg("--script")
            .arg(&path)
            .output()
            .unwrap();
        fs::remove_file(&path).unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{stderr}");
        assert!(stderr.contains(diagnostic), "{stderr}");
    }
}

#[test]
fn scene_and_taps_reach_the_tree_and_pixels() {
    let dir = std::env::temp_dir().join(format!("swift-watch-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let png = dir.join("view.png");
    let tree = dir.join("view.json");
    let render = |args: &[&str], count: u32| {
        let status = Command::new(env!("CARGO_BIN_EXE_tally"))
            .args(args)
            .args(["--scale", "2", "--snap"])
            .arg(&png)
            .arg("--tree")
            .arg(&tree)
            .status()
            .unwrap();
        assert!(status.success());
        let screen: Value = serde_json::from_slice(&fs::read(&tree).unwrap()).unwrap();
        assert_eq!(screen["warnings"], json!([]));
        let elements = screen["elements"].as_array().unwrap();
        let label = elements.iter().find(|e| e["key"] == "count").unwrap();
        assert_eq!(label["text"], format!("Swifts counted: {count}"));
        let image = inuit_image::decode(&fs::read(&png).unwrap()).unwrap();
        assert_eq!((image.width, image.height), (720, 360));
        let pixel = |x: usize, y: usize| &image.pixels[(720 * y + x) * 4..][..4];
        assert_eq!(pixel(0, 0), [250, 248, 239, 255]);
        assert_eq!(pixel(150, 225), [28, 46, 50, 255]);
        image.pixels
    };
    let before = render(&["--scene", "dawn"], 12);
    let after = render(&["--scene", "dawn", "--script", "taps.json"], 15);
    fs::remove_dir_all(dir).unwrap();
    let buttons = 180 * 720 * 4;
    assert_ne!(&before[..buttons], &after[..buttons]);
    assert_eq!(&before[buttons..], &after[buttons..]);
}
