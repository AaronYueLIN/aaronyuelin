//! Minimal glTF binary reader for the two authored assets.
//! Interleaved `byteStride` layouts are rejected: the shipped GLBs are tightly packed.

use serde_json::Value;

pub struct Glb<'a> {
    pub json: Value,
    pub bin: &'a [u8],
}

pub fn parse_glb(bytes: &[u8]) -> Result<Glb<'_>, String> {
    if bytes.len() < 20 || &bytes[..4] != b"glTF" {
        return Err("not a GLB".into());
    }
    let _version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let _length = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let json_type = &bytes[16..20];
    if json_type != b"JSON" {
        return Err("GLB JSON chunk is missing".into());
    }
    let json_end = 20 + json_len;
    if json_end > bytes.len() {
        return Err("GLB JSON chunk is truncated".into());
    }
    let json: Value = serde_json::from_slice(&bytes[20..json_end]).map_err(|err| err.to_string())?;
    if json_end + 8 > bytes.len() {
        return Err("GLB is missing its binary chunk".into());
    }
    let bin_len = u32::from_le_bytes(bytes[json_end..json_end + 4].try_into().unwrap()) as usize;
    let bin_type = &bytes[json_end + 4..json_end + 8];
    if bin_type != b"BIN\0" {
        return Err("GLB binary chunk is missing".into());
    }
    let bin_start = json_end + 8;
    let bin_end = bin_start + bin_len;
    if bin_end > bytes.len() {
        return Err("GLB binary chunk is truncated".into());
    }
    Ok(Glb { json, bin: &bytes[bin_start..bin_end] })
}

pub struct Accessor<'a> {
    pub count: usize,
    pub component_type: u32,
    pub components: usize,
    pub bytes: &'a [u8],
}

pub fn accessor<'a>(glb: &'a Glb<'_>, index: usize) -> Result<Accessor<'a>, String> {
    let acc = glb.json["accessors"]
        .get(index)
        .ok_or_else(|| format!("missing accessor {index}"))?;
    if acc.get("sparse").is_some() {
        return Err(format!("accessor {index} is sparse"));
    }
    let view_index = acc["bufferView"].as_u64().ok_or_else(|| format!("accessor {index} has no bufferView"))? as usize;
    let view = glb.json["bufferViews"]
        .get(view_index)
        .ok_or_else(|| format!("missing bufferView {view_index}"))?;
    if view.get("byteStride").is_some() {
        return Err(format!("bufferView {view_index} is interleaved"));
    }
    let count = acc["count"].as_u64().ok_or_else(|| format!("accessor {index} has no count"))? as usize;
    let component_type = acc["componentType"].as_u64().ok_or_else(|| format!("accessor {index} has no component type"))? as u32;
    let components = match acc["type"].as_str().unwrap_or("") {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        other => return Err(format!("accessor {index} type {other} is unsupported")),
    };
    let component_size = match component_type {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        other => return Err(format!("accessor {index} component type {other} is unsupported")),
    };
    let view_off = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let view_len = view["byteLength"].as_u64().ok_or_else(|| format!("bufferView {view_index} has no length"))? as usize;
    let acc_off = acc["byteOffset"].as_u64().unwrap_or(0) as usize;
    let nbytes = count
        .checked_mul(components)
        .and_then(|n| n.checked_mul(component_size))
        .ok_or_else(|| format!("accessor {index} size overflow"))?;
    if acc_off + nbytes > view_len {
        return Err(format!("accessor {index} exceeds its bufferView"));
    }
    let start = view_off + acc_off;
    let end = start + nbytes;
    if end > glb.bin.len() {
        return Err(format!("accessor {index} exceeds the GLB binary"));
    }
    Ok(Accessor { count, component_type, components, bytes: &glb.bin[start..end] })
}

pub fn read_f32(acc: &Accessor<'_>, components: usize) -> Result<Vec<f32>, String> {
    if acc.component_type != 5126 || acc.components != components {
        return Err(format!("expected f32 VEC{components}, found type {} x{}", acc.component_type, acc.components));
    }
    let mut out = Vec::with_capacity(acc.count * components);
    for chunk in acc.bytes.chunks_exact(4) {
        out.push(f32::from_le_bytes(chunk.try_into().unwrap()));
    }
    Ok(out)
}

pub fn read_indices(acc: &Accessor<'_>) -> Result<Vec<u32>, String> {
    if acc.components != 1 {
        return Err("index accessor is not SCALAR".into());
    }
    let mut out = Vec::with_capacity(acc.count);
    match acc.component_type {
        5121 => out.extend(acc.bytes.iter().map(|b| *b as u32)),
        5123 => {
            for chunk in acc.bytes.chunks_exact(2) {
                out.push(u16::from_le_bytes(chunk.try_into().unwrap()) as u32);
            }
        }
        5125 => {
            for chunk in acc.bytes.chunks_exact(4) {
                out.push(u32::from_le_bytes(chunk.try_into().unwrap()));
            }
        }
        other => return Err(format!("index component type {other} is unsupported")),
    }
    Ok(out)
}

pub fn triangle_count(glb: &Glb<'_>) -> Result<u32, String> {
    let mut total = 0u32;
    for mesh in glb.json["meshes"].as_array().ok_or("GLB has no meshes")? {
        for prim in mesh["primitives"].as_array().ok_or("mesh has no primitives")? {
            let mode = prim["mode"].as_u64().unwrap_or(4);
            if mode != 4 {
                return Err(format!("primitive mode {mode} is not triangles"));
            }
            let indices = prim["indices"].as_u64().ok_or("primitive has no indices")? as usize;
            let count = glb.json["accessors"][indices]["count"].as_u64().ok_or("index accessor has no count")?;
            if count % 3 != 0 {
                return Err("index count is not a multiple of 3".into());
            }
            total = total.saturating_add((count / 3) as u32);
        }
    }
    Ok(total)
}

pub fn vertex_count(glb: &Glb<'_>) -> Result<u32, String> {
    let mut total = 0u32;
    for mesh in glb.json["meshes"].as_array().ok_or("GLB has no meshes")? {
        for prim in mesh["primitives"].as_array().ok_or("mesh has no primitives")? {
            let pos = prim["attributes"]["POSITION"].as_u64().ok_or("primitive has no POSITION")? as usize;
            let count = glb.json["accessors"][pos]["count"].as_u64().ok_or("position accessor has no count")?;
            total = total.saturating_add(count as u32);
        }
    }
    Ok(total)
}

pub fn buffer_view<'a>(glb: &'a Glb<'_>, index: usize) -> Result<&'a [u8], String> {
    let view = glb.json["bufferViews"]
        .get(index)
        .ok_or_else(|| format!("missing bufferView {index}"))?;
    let off = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let len = view["byteLength"].as_u64().ok_or_else(|| format!("bufferView {index} has no length"))? as usize;
    let end = off + len;
    if end > glb.bin.len() {
        return Err(format!("bufferView {index} exceeds the GLB binary"));
    }
    Ok(&glb.bin[off..end])
}
