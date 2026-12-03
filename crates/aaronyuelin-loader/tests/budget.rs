use std::fs;
use std::path::PathBuf;

use aaronyuelin_loader::decode_model;
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_parts(paths: &[&str]) -> Vec<u8> {
    let root = repo_root();
    let mut bytes = Vec::new();
    for path in paths {
        bytes.extend(fs::read(root.join(path)).unwrap_or_else(|err| panic!("read {path}: {err}")));
    }
    bytes
}

fn policy() -> Value {
    let text = fs::read_to_string(repo_root().join("public/assets/asset-manifest.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn football_glb() -> Vec<u8> {
    read_parts(&[
        "public/assets/glb/football.4k.b022e4b93a8701be.glb.part00",
        "public/assets/glb/football.4k.b022e4b93a8701be.glb.part01",
        "public/assets/glb/football.4k.b022e4b93a8701be.glb.part02",
    ])
}

#[test]
fn manifest_ceiling_is_enforced_and_matches_authored_4k() {
    let manifest = policy();
    assert!(manifest["policy"].get("upload").is_none());
    assert_eq!(manifest["policy"]["runtimeMaxSide"].as_u64(), Some(4096));
    assert_eq!(manifest["policy"]["targetSide"].as_u64(), Some(4096));
    let html = fs::read_to_string(repo_root().join("public/index.html")).unwrap();
    let start = html.find("id=\"texture-manifest\">").expect("inline manifest");
    let json_start = html[start..].find('>').unwrap() + start + 1;
    let json_end = html[json_start..].find("</script>").unwrap() + json_start;
    let inline: Value = serde_json::from_str(&html[json_start..json_end]).expect("inline manifest json");
    assert_eq!(inline["policy"]["runtimeMaxSide"], manifest["policy"]["runtimeMaxSide"]);
    assert!(inline["policy"].get("upload").is_none());
}

#[test]
fn authored_files_pass_through_at_the_ceiling() {
    let max_side = policy()["policy"]["runtimeMaxSide"].as_u64().unwrap() as u32;
    let decoded = decode_model(&football_glb(), "football", max_side).expect("football decode");
    let header: Value = serde_json::from_str(&decoded.header).unwrap();
    let stats = &header["stats"];
    assert_eq!(stats["sourceTriangles"].as_u64(), Some(810_592));
    assert_eq!(stats["triangles"].as_u64(), Some(810_592));
    assert_eq!(stats["sourceVertices"].as_u64(), Some(419_850));
    assert_eq!(stats["vertices"].as_u64(), Some(419_850));
    for image in header["images"].as_array().unwrap() {
        assert_eq!(image["kind"], "png");
        assert_eq!(image["width"], image["srcWidth"]);
        let width = image["width"].as_u64().unwrap();
        assert!(width <= max_side as u64);
        let name = image["name"].as_str().unwrap();
        if name.starts_with("football-") {
            assert_eq!(width, 4096);
        }
    }
}

#[test]
fn load_time_cap_resizes_pixels_without_changing_the_mesh() {
    let decoded = decode_model(&football_glb(), "football", 2048).expect("capped football");
    let header: Value = serde_json::from_str(&decoded.header).unwrap();
    assert_eq!(header["stats"]["triangles"].as_u64(), Some(810_592));
    assert_eq!(header["stats"]["vertices"].as_u64(), Some(419_850));
    for image in header["images"].as_array().unwrap() {
        let name = image["name"].as_str().unwrap();
        let width = image["width"].as_u64().unwrap();
        assert!(width <= 2048, "{name} is {width}");
        if name.starts_with("football-") {
            assert_eq!(image["srcWidth"].as_u64(), Some(4096));
            assert_eq!(width, 2048);
            assert_eq!(image["kind"], "rgba");
        }
        if name.starts_with("stitch-") {
            assert_eq!(width, 256);
            assert_eq!(image["kind"], "png");
        }
    }
}

#[test]
fn room_meshes_and_maps_stay_authored() {
    let max_side = policy()["policy"]["runtimeMaxSide"].as_u64().unwrap() as u32;
    let bytes = read_parts(&[
        "public/assets/glb/room-goal.4k.3988b0da4c17eaf0.glb.part00",
        "public/assets/glb/room-goal.4k.3988b0da4c17eaf0.glb.part01",
    ]);
    let decoded = decode_model(&bytes, "room", max_side).expect("room decode");
    let header: Value = serde_json::from_str(&decoded.header).unwrap();
    assert_eq!(header["stats"]["triangles"].as_u64(), Some(8420));
    assert_eq!(header["stats"]["sourceTriangles"].as_u64(), Some(8420));
    let mut strips = 0;
    let mut frames = 0;
    for node in header["nodes"].as_array().unwrap() {
        match node["extras"]["role"].as_str() {
            Some("light-strip") => strips += 1,
            Some("goal-frame") => frames += 1,
            _ => {}
        }
    }
    assert_eq!(strips, 27);
    assert_eq!(frames, 1);
    assert_eq!(header["nodes"].as_array().unwrap().len(), 72);
    for image in header["images"].as_array().unwrap() {
        assert_eq!(image["kind"], "png");
        assert_eq!(image["width"].as_u64(), Some(4096));
        assert_eq!(image["srcWidth"].as_u64(), Some(4096));
    }
}
