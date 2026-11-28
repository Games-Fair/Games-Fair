// SPDX-License-Identifier: GPL-2.0-or-later
//! The game illustrations, icon masters and their source drawings are original Games Fair art.
use std::fs;
use std::path::Path;

fn check_svg_art(dir: &Path) -> usize {
    let mut count = 0;
    for entry in fs::read_dir(dir).expect("original art directory") {
        let entry = entry.expect("art file");
        let path = entry.path();
        if entry.file_type().expect("art file type").is_dir() {
            count += check_svg_art(&path);
        } else if path.extension().is_some_and(|ext| ext == "svg") {
            let svg = fs::read_to_string(&path).expect("SVG source");
            let notices: Vec<_> = svg
                .split("<!--")
                .skip(1)
                .filter_map(|comment| comment.split_once("-->"))
                .filter_map(|(comment, _)| comment.split_once("SPDX-License-Identifier:"))
                .map(|(_, license)| license.trim())
                .collect();
            assert_eq!(notices, ["CC-BY-SA-4.0"], "{}", path.display());
            count += 1;
        }
    }
    count
}

#[test]
fn original_svg_art_carries_its_resource_license() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for dir in ["scripts/art", "resource/icons", "resource/assets"] {
        assert!(
            check_svg_art(&root.join(dir)) > 0,
            "missing artwork in {dir}"
        );
    }
}
