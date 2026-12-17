use serde::Deserialize;
use std::fs::read;
#[derive(Deserialize)]
struct PackageJson {
    version: String, // we only need the version
}

fn main() {
    // package.json 在仓库根（backend/tauri 往上两级），改版本号后要重跑 build.rs 刷新 LUCKY_VERSION
    println!("cargo:rerun-if-changed=../../package.json");
    let mut pkg_json = read("../../package.json").unwrap();
    let pkg_json: PackageJson = simd_json::from_slice(&mut pkg_json).unwrap();
    println!("cargo:rustc-env=LUCKY_VERSION={}", pkg_json.version);
    tauri_build::build()
}
