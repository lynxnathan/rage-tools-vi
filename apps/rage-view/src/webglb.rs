//! A self-contained glTF 2.0 binary (GLB) of the scene the viewer drew, for the web workbench.
//!
//! Every part is already in the viewer's world: positions and normals after the `--y-up` rotation
//! and its reverse into glTF's Y-up, textures baked through the same palette/tint code as the PNG,
//! normal maps embedded. The browser then only has to orbit a camera; the server does not render
//! on every mouse move.

use std::collections::HashMap;
use std::io::Cursor;

use crate::render::{Corner, Image, Paint};

fn png_bytes(image: &Image) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(Cursor::new(&mut out), image.width.max(1), image.height.max(1));
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&image.rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

fn f32_json(v: f32) -> String {
    if v.is_finite() { format!("{v}") } else { "0".to_string() }
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ")
}

struct Bin {
    data: Vec<u8>,
    views: Vec<String>,
}

impl Bin {
    fn new() -> Self {
        Bin { data: Vec::new(), views: Vec::new() }
    }
    fn pad(&mut self) {
        while self.data.len() % 4 != 0 {
            self.data.push(0);
        }
    }
    fn push_view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        self.pad();
        let offset = self.data.len();
        self.data.extend_from_slice(bytes);
        let view = match target {
            Some(t) => format!(
                "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{},\"target\":{t}}}",
                bytes.len()
            ),
            None => format!(
                "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}}}",
                bytes.len()
            ),
        };
        self.views.push(view);
        self.views.len() - 1
    }
    fn push_png(&mut self, image: &Image) -> Result<usize, String> {
        let png = png_bytes(image)?;
        Ok(self.push_view(&png, None))
    }
}

fn accessor(view: usize, component_type: u32, count: usize, kind: &str, min: Option<[f32; 3]>, max: Option<[f32; 3]>) -> String {
    let minmax = match (min, max) {
        (Some(lo), Some(hi)) => format!(
            ",\"min\":[{},{},{}],\"max\":[{},{},{}]",
            f32_json(lo[0]), f32_json(lo[1]), f32_json(lo[2]),
            f32_json(hi[0]), f32_json(hi[1]), f32_json(hi[2])
        ),
        _ => String::new(),
    };
    format!(
        "{{\"bufferView\":{view},\"componentType\":{component_type},\"count\":{count},\"type\":\"{kind}\"{minmax}}}"
    )
}

/// Writes a GLB of all parts: one node/mesh/primitive per part, one material per part.
/// `parts` holds corners in the viewer's Z-up world (after `--y-up`); this converts them to glTF's
/// Y-up by `(x, y, z) -> (x, z, -y)` (the inverse of the viewer's `y_up_to_z_up`).
pub fn write_glb(path: &str, parts: &[(Vec<Corner>, Paint)]) -> Result<(), String> {
    write_glb_labeled(path, parts, &[])
}

/// Like `write_glb`, with an optional label per part (e.g. `hair`) written as the glTF material
/// name so web viewers can give it the right shading model.
pub fn write_glb_labeled(path: &str, parts: &[(Vec<Corner>, Paint)], labels: &[String]) -> Result<(), String> {
    let mut bin = Bin::new();
    let mut accessors: Vec<String> = Vec::new();
    let mut meshes: Vec<String> = Vec::new();
    let mut nodes: Vec<String> = Vec::new();
    let mut materials: Vec<String> = Vec::new();
    let mut textures: Vec<String> = Vec::new();
    let mut images: Vec<String> = Vec::new();

    for (part_index, (corners, paint)) in parts.iter().enumerate() {
        if corners.len() < 3 {
            continue;
        }
        let mut dedup: HashMap<[u32; 8], u32> = HashMap::new();
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut normals: Vec<[f32; 3]> = Vec::new();
        let mut uvs: Vec<[f32; 2]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut to_y_up = |c: &Corner| -> ([f32; 3], [f32; 3], [f32; 2]) {
            let [x, y, z] = c.position;
            let [nx, ny, nz] = c.normal;
            // Z-up -> glTF Y-up; normal scale is 1 so rotation only.
            ([x, z, -y], [nx, nz, -ny], [c.uv[0], 1.0 - c.uv[1]])
        };
        for tri in corners.chunks_exact(3) {
            for corner in tri {
                let (position, normal, uv) = to_y_up(corner);
                let key = [
                    position[0].to_bits(), position[1].to_bits(), position[2].to_bits(),
                    normal[0].to_bits(), normal[1].to_bits(), normal[2].to_bits(),
                    uv[0].to_bits(), uv[1].to_bits(),
                ];
                let index = if let Some(&existing) = dedup.get(&key) {
                    existing
                } else {
                    let next = positions.len() as u32;
                    positions.push(position);
                    normals.push(normal);
                    uvs.push(uv);
                    dedup.insert(key, next);
                    next
                };
                indices.push(index);
            }
        }
        if positions.is_empty() || indices.is_empty() {
            continue;
        }
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in &positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let pos_bytes: Vec<u8> = positions.iter().flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes())).collect();
        let pos_view = bin.push_view(&pos_bytes, Some(34962));
        let pos_acc = accessors.len();
        accessors.push(accessor(pos_view, 5126, positions.len(), "VEC3", Some(lo), Some(hi)));

        let nrm_bytes: Vec<u8> = normals.iter().flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes())).collect();
        let nrm_view = bin.push_view(&nrm_bytes, Some(34962));
        let nrm_acc = accessors.len();
        accessors.push(accessor(nrm_view, 5126, normals.len(), "VEC3", None, None));

        let uv_bytes: Vec<u8> = uvs.iter().flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes())).collect();
        let uv_view = bin.push_view(&uv_bytes, Some(34962));
        let uv_acc = accessors.len();
        accessors.push(accessor(uv_view, 5126, uvs.len(), "VEC2", None, None));

        let idx_bytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let idx_view = bin.push_view(&idx_bytes, Some(34963));
        let idx_acc = accessors.len();
        accessors.push(accessor(idx_view, 5125, indices.len(), "SCALAR", None, None));

        let base = if paint.texture.is_some() { [1.0f32, 1.0, 1.0] } else { paint.tint };
        let label = labels.get(part_index).map(|s| s.trim()).filter(|s| !s.is_empty());
        let material_name = match label {
            Some(name) => json_escape(name),
            None => format!("part{part_index}"),
        };
        let mut material = format!(
            "{{\"name\":\"{material_name}\",\"doubleSided\":true,\"pbrMetallicRoughness\":{{\"metallicFactor\":0.0,\"roughnessFactor\":1.0,\"baseColorFactor\":[{},{},{},1.0]",
            f32_json(base[0]), f32_json(base[1]), f32_json(base[2])
        );
        if let Some(texture) = &paint.texture {
            let view = bin.push_png(texture)?;
            let image_index = images.len();
            images.push(format!("{{\"bufferView\":{view},\"mimeType\":\"image/png\"}}"));
            let texture_index = textures.len();
            textures.push(format!("{{\"source\":{image_index},\"sampler\":0}}"));
            material.push_str(&format!(",\"baseColorTexture\":{{\"index\":{texture_index}}}"));
        }
        material.push_str("}");
        if let Some(normal) = &paint.normal {
            let view = bin.push_png(normal)?;
            let image_index = images.len();
            images.push(format!("{{\"bufferView\":{view},\"mimeType\":\"image/png\"}}"));
            let texture_index = textures.len();
            textures.push(format!("{{\"source\":{image_index},\"sampler\":0}}"));
            material.push_str(&format!(",\"normalTexture\":{{\"index\":{texture_index}}}"));
        }
        material.push('}');
        let material_index = materials.len();
        materials.push(material);

        let mesh_index = meshes.len();
        meshes.push(format!(
            "{{\"name\":\"part{part_index}\",\"primitives\":[{{\"attributes\":{{\"POSITION\":{pos_acc},\"NORMAL\":{nrm_acc},\"TEXCOORD_0\":{uv_acc}}},\"indices\":{idx_acc},\"material\":{material_index}}}]}}"
        ));
        nodes.push(format!("{{\"name\":\"part{part_index}\",\"mesh\":{mesh_index}}}"));
    }

    if nodes.is_empty() {
        return Err("no geometry to write".to_string());
    }
    bin.pad();
    let bin_len = bin.data.len();
    let json = format!(
        "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"rage-view webglb\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\"nodes\":[{}],\"meshes\":[{}],\"materials\":[{}],\"textures\":[{}],\"images\":[{}],\"samplers\":[{{\"magFilter\":9729,\"minFilter\":9987,\"wrapS\":10497,\"wrapT\":10497}}],\"bufferViews\":[{}],\"accessors\":[{}],\"buffers\":[{{\"byteLength\":{bin_len}}}]}}",
        (0..nodes.len()).map(|i| i.to_string()).collect::<Vec<_>>().join(","),
        nodes.join(","),
        meshes.join(","),
        materials.join(","),
        textures.join(","),
        images.join(","),
        bin.views.join(","),
        accessors.join(",")
    );
    let mut json_bytes = json.into_bytes();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin_len;
    let mut glb = Vec::with_capacity(total);
    glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin_len as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    glb.extend_from_slice(&bin.data);

    let tmp = format!("{path}.tmp");
    std::fs::write(&tmp, &glb).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}
