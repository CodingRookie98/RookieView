// SPDX-License-Identifier: GPL-3.0-only
//! Build script: embed the Windows executable icon resource.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=resources/rookieview.rc");
    println!("cargo:rerun-if-changed=../../assets/icons/rookieview.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir = match std::env::var_os("CARGO_MANIFEST_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => return,
    };
    let icon_dir = manifest_dir.join("../../assets/icons");
    let compiled = embed_resource::compile(
        manifest_dir.join("resources/rookieview.rc"),
        embed_resource::ParamsIncludeDirs([icon_dir]),
    )
    .manifest_optional();
    if let Err(error) = compiled {
        panic!("failed to compile Windows icon resource: {error}");
    }
}
