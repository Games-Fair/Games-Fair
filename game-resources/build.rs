// SPDX-License-Identifier: GPL-2.0-or-later
fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut plan = day_build::plan_resources(&root).expect("shared game resources");
    // Each crate exposes its own strings. This leaf crate only exports shared assets.
    plan.locales.clear();
    plan.strings.clear();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("day_resources.rs"), day_build::render(&plan))
        .expect("resource accessors");
    println!("cargo:rerun-if-changed=../resource");
}
