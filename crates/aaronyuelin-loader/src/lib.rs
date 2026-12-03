//! First-party GLB loader for the homepage assets.
//!
//! It runs in a Worker (compiled to WASM) and returns the authored geometry
//! plus pixels. JavaScript creates the Three.js objects and uploads them.
//! Meshes are not simplified: triangle counts are checked against the source.
//! Textures larger than `max_side` are box-filtered; textures that already fit
//! are returned as the original PNG so the browser can decode them off the
//! main thread. The site policy is the authored 4096 ceiling, so today's maps
//! are not reduced. A tighter cap is a later 3D decision.

mod gltf;
mod image;

use serde_json::{json, Value};

use gltf::{accessor, buffer_view, parse_glb, read_f32, read_indices, triangle_count, vertex_count};
use image::{decode_png_rgba, fit_side, png_ihdr_size, resize_rgba, SampleSpace};

pub struct Decoded {
    pub header: String,
    pub bytes: Vec<u8>,
}

pub fn decode_model(glb_bytes: &[u8], kind: &str, max_side: u32) -> Result<Decoded, String> {
    if kind != "football" && kind != "room" {
        return Err(format!("unknown asset kind {kind}"));
    }
    if max_side < 1 || max_side > 8192 {
        return Err(format!("texture max side {max_side} is outside 1..8192"));
    }
    let glb = parse_glb(glb_bytes)?;
    let source_triangles = triangle_count(&glb)?;
    let source_vertices = vertex_count(&glb)?;
    let geometry = build_copied(&glb)?;
    let images = build_images(&glb, max_side)?;
    pack(kind, max_side, source_triangles, source_vertices, geometry, images, &glb.json)
}

struct BuiltGeometry {
    primitives: Vec<Primitive>,
    meshes: Vec<Value>,
}

struct Primitive {
    material: u32,
    positions: Vec<f32>,
    normals: Vec<f32>,
    uvs: Vec<f32>,
    tangents: Option<Vec<f32>>,
    indices: Vec<u32>,
}

struct BuiltImage {
    name: String,
    kind: &'static str,
    color_space: &'static str,
    src_width: u32,
    src_height: u32,
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

fn build_copied(glb: &gltf::Glb<'_>) -> Result<BuiltGeometry, String> {
    let meshes_json = glb.json["meshes"].as_array().ok_or("GLB has no meshes")?;
    let mut primitives = Vec::new();
    let mut meshes = Vec::new();
    for mesh in meshes_json {
        let mut prim_ids = Vec::new();
        for prim in mesh["primitives"].as_array().ok_or("mesh has no primitives")? {
            let material = prim["material"].as_u64().ok_or("primitive has no material")? as u32;
            let id = primitives.len() as u32;
            primitives.push(copy_primitive(glb, prim, material, true)?);
            prim_ids.push(id);
        }
        meshes.push(json!({ "name": mesh["name"].as_str().unwrap_or(""), "primitives": prim_ids }));
    }
    Ok(BuiltGeometry { primitives, meshes })
}

fn copy_primitive(glb: &gltf::Glb<'_>, prim: &Value, material: u32, allow_missing_uv: bool) -> Result<Primitive, String> {
    let mode = prim["mode"].as_u64().unwrap_or(4);
    if mode != 4 {
        return Err(format!("primitive mode {mode} is not triangles"));
    }
    let attrs = &prim["attributes"];
    let positions = read_f32(&accessor(glb, required_attr(attrs, "POSITION")?)?, 3)?;
    let normals = read_f32(&accessor(glb, required_attr(attrs, "NORMAL")?)?, 3)?;
    let uvs = if attrs.get("TEXCOORD_0").is_some() {
        read_f32(&accessor(glb, required_attr(attrs, "TEXCOORD_0")?)?, 2)?
    } else if allow_missing_uv {
        vec![0.0; (positions.len() / 3) * 2]
    } else {
        return Err("primitive has no TEXCOORD_0".into());
    };
    let tangents = if attrs.get("TANGENT").is_some() {
        Some(read_f32(&accessor(glb, required_attr(attrs, "TANGENT")?)?, 4)?)
    } else {
        None
    };
    let indices = read_indices(&accessor(glb, prim["indices"].as_u64().ok_or("primitive has no indices")? as usize)?)?;
    Ok(Primitive { material, positions, normals, uvs, tangents, indices })
}

fn required_attr(attrs: &Value, name: &str) -> Result<usize, String> {
    attrs[name].as_u64().map(|n| n as usize).ok_or_else(|| format!("primitive has no {name}"))
}

fn build_images(glb: &gltf::Glb<'_>, max_side: u32) -> Result<Vec<BuiltImage>, String> {
    let images = glb.json["images"].as_array().ok_or("GLB has no images")?;
    let spaces = image_spaces(&glb.json, images.len())?;
    let mut out = Vec::with_capacity(images.len());
    for (index, image) in images.iter().enumerate() {
        let mime = image["mimeType"].as_str().unwrap_or("");
        if mime != "image/png" {
            return Err(format!("image {index} is {mime}, not a PNG"));
        }
        let view = image["bufferView"].as_u64().ok_or_else(|| format!("image {index} is not embedded"))? as usize;
        let png = buffer_view(glb, view)?;
        let (src_width, src_height) = png_ihdr_size(png)?;
        let (width, height) = fit_side(src_width, src_height, max_side);
        let name = image["name"].as_str().unwrap_or("").to_string();
        let space = spaces[index];
        if width == src_width && height == src_height {
            out.push(BuiltImage {
                name,
                kind: "png",
                color_space: color_space_name(space),
                src_width,
                src_height,
                width,
                height,
                bytes: png.to_vec(),
            });
            continue;
        }
        let (_dw, _dh, rgba) = decode_png_rgba(png)?;
        if _dw != src_width || _dh != src_height {
            return Err(format!("image {index} IHDR {src_width}x{src_height} does not match the decoded size"));
        }
        let resized = resize_rgba(&rgba, src_width, src_height, width, height, space)?;
        out.push(BuiltImage {
            name,
            kind: "rgba",
            color_space: color_space_name(space),
            src_width,
            src_height,
            width,
            height,
            bytes: resized,
        });
    }
    Ok(out)
}

fn color_space_name(space: SampleSpace) -> &'static str {
    match space {
        SampleSpace::Srgb => "srgb",
        SampleSpace::Linear | SampleSpace::Normal => "linear",
    }
}

fn image_spaces(json: &Value, count: usize) -> Result<Vec<SampleSpace>, String> {
    let textures = json["textures"].as_array().ok_or("GLB has no textures")?;
    let mut base = vec![false; count];
    let mut normal = vec![false; count];
    let mut other = vec![false; count];
    let materials = json["materials"].as_array().ok_or("GLB has no materials")?;
    for mat in materials {
        mark(&mut base, textures, tex_index(&mat["pbrMetallicRoughness"]["baseColorTexture"]))?;
        mark(&mut normal, textures, tex_index(&mat["normalTexture"]))?;
        mark(&mut other, textures, tex_index(&mat["pbrMetallicRoughness"]["metallicRoughnessTexture"]))?;
    }
    Ok((0..count)
        .map(|i| {
            if base[i] {
                SampleSpace::Srgb
            } else if normal[i] && !other[i] {
                SampleSpace::Normal
            } else {
                SampleSpace::Linear
            }
        })
        .collect())
}

fn tex_index(slot: &Value) -> Option<u64> {
    slot["index"].as_u64()
}

fn mark(flags: &mut [bool], textures: &[Value], texture_index: Option<u64>) -> Result<(), String> {
    let Some(index) = texture_index else { return Ok(()) };
    let source = textures
        .get(index as usize)
        .and_then(|tex| tex["source"].as_u64())
        .ok_or_else(|| format!("texture {index} has no image"))? as usize;
    if source >= flags.len() {
        return Err(format!("texture {index} points at missing image {source}"));
    }
    flags[source] = true;
    Ok(())
}

struct Packer {
    buf: Vec<u8>,
}

impl Packer {
    fn align(&mut self) {
        while self.buf.len() % 4 != 0 {
            self.buf.push(0);
        }
    }

    fn push_bytes(&mut self, data: &[u8]) -> (usize, usize) {
        self.align();
        let offset = self.buf.len();
        self.buf.extend_from_slice(data);
        (offset, data.len())
    }

    fn push_f32(&mut self, data: &[f32]) -> usize {
        self.align();
        let offset = self.buf.len();
        for value in data {
            self.buf.extend_from_slice(&value.to_le_bytes());
        }
        offset
    }

    fn push_u32(&mut self, data: &[u32]) -> usize {
        self.align();
        let offset = self.buf.len();
        for value in data {
            self.buf.extend_from_slice(&value.to_le_bytes());
        }
        offset
    }
}

fn pack(
    kind: &str,
    max_side: u32,
    source_triangles: u32,
    source_vertices: u32,
    geometry: BuiltGeometry,
    images: Vec<BuiltImage>,
    json_root: &Value,
) -> Result<Decoded, String> {
    let mut packer = Packer { buf: Vec::new() };
    let mut image_entries = Vec::new();
    for image in &images {
        let (offset, byte_length) = packer.push_bytes(&image.bytes);
        image_entries.push(json!({
            "name": image.name,
            "kind": image.kind,
            "colorSpace": image.color_space,
            "srcWidth": image.src_width,
            "srcHeight": image.src_height,
            "width": image.width,
            "height": image.height,
            "offset": offset,
            "byteLength": byte_length,
        }));
    }
    let mut prim_entries = Vec::new();
    let mut triangles = 0u32;
    let mut vertices = 0u32;
    for prim in &geometry.primitives {
        let position = packer.push_f32(&prim.positions);
        let normal = packer.push_f32(&prim.normals);
        let uv = packer.push_f32(&prim.uvs);
        let tangent = prim.tangents.as_ref().map(|values| packer.push_f32(values));
        let index = packer.push_u32(&prim.indices);
        let vertex_count = (prim.positions.len() / 3) as u32;
        let index_count = prim.indices.len() as u32;
        triangles += index_count / 3;
        vertices += vertex_count;
        prim_entries.push(json!({
            "material": prim.material,
            "vertices": vertex_count,
            "position": { "offset": position, "count": vertex_count },
            "normal": { "offset": normal, "count": vertex_count },
            "uv": { "offset": uv, "count": vertex_count },
            "tangent": tangent.map(|offset| json!({ "offset": offset, "count": vertex_count })),
            "index": { "offset": index, "count": index_count },
        }));
    }
    for image in &images {
        if image.width > max_side || image.height > max_side {
            return Err(format!("{} is {}x{} after the {}px cap", image.name, image.width, image.height, max_side));
        }
    }
    if triangles != source_triangles || vertices != source_vertices {
        return Err(format!("authored mesh changed ({source_triangles} tris/{source_vertices} verts -> {triangles}/{vertices})"));
    }
    let scene_index = json_root["scene"].as_u64().unwrap_or(0) as usize;
    let scene_nodes = json_root["scenes"]
        .get(scene_index)
        .and_then(|scene| scene["nodes"].as_array())
        .cloned()
        .unwrap_or_default();
    let nodes: Vec<Value> = json_root["nodes"]
        .as_array()
        .ok_or("GLB has no nodes")?
        .iter()
        .map(|node| {
            json!({
                "name": node["name"].as_str().unwrap_or(""),
                "mesh": node["mesh"],
                "extras": node.get("extras").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    let samplers = json_root["samplers"].clone();
    let textures: Vec<Value> = json_root["textures"]
        .as_array()
        .ok_or("GLB has no textures")?
        .iter()
        .map(|tex| {
            let sampler_index = tex["sampler"].as_u64().unwrap_or(0) as usize;
            json!({
                "source": tex["source"],
                "sampler": samplers.get(sampler_index).cloned().unwrap_or(json!({})),
            })
        })
        .collect();
    let header = json!({
        "kind": kind,
        "maxSide": max_side,
        "stats": {
            "sourceTriangles": source_triangles,
            "sourceVertices": source_vertices,
            "triangles": triangles,
            "vertices": vertices,
            "images": image_entries.iter().map(|image| json!({
                "name": image["name"],
                "srcWidth": image["srcWidth"],
                "srcHeight": image["srcHeight"],
                "width": image["width"],
                "height": image["height"],
            })).collect::<Vec<_>>(),
        },
        "materials": json_root["materials"].clone(),
        "textures": textures,
        "images": image_entries,
        "primitives": prim_entries,
        "meshes": geometry.meshes,
        "nodes": nodes,
        "sceneNodes": scene_nodes,
    });
    Ok(Decoded {
        header: header.to_string(),
        bytes: packer.buf,
    })
}

#[cfg(target_arch = "wasm32")]
mod wasm_api {
    use super::decode_model;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub struct DecodedAsset {
        header: String,
        bytes: Vec<u8>,
    }

    #[wasm_bindgen]
    impl DecodedAsset {
        #[wasm_bindgen(getter)]
        pub fn header(&self) -> String {
            self.header.clone()
        }

        #[wasm_bindgen(js_name = takeBytes)]
        pub fn take_bytes(&mut self) -> Vec<u8> {
            std::mem::take(&mut self.bytes)
        }
    }

    /// `kind` is `football` or `room`. `max_side` is the texture ceiling.
    /// Geometry is returned at the authored triangle count.
    #[wasm_bindgen(js_name = decodeAsset)]
    pub fn decode_asset(bytes: &[u8], kind: &str, max_side: u32) -> Result<DecodedAsset, JsValue> {
        decode_model(bytes, kind, max_side)
            .map(|decoded| DecodedAsset { header: decoded.header, bytes: decoded.bytes })
            .map_err(|err| JsValue::from_str(&err))
    }
}
