//! glTF 2.0 writer: one `.gltf` and one `.bin`, no dependencies.
//!
//! What it writes is what the viewer and Blender both read: positions, normals, one
//! texture-coordinate set, joints and weights when the mesh is skinned, and the
//! triangle indices — one primitive per material, one buffer for all of them.

use crate::Scene;

/// What the write produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    pub json: usize,
    pub bin: usize,
    pub primitives: usize,
}

/// Writes `scene` as `<stem>.gltf` and `<stem>.bin`.
pub fn write(scene: &Scene, stem: &str) -> std::io::Result<Written> {
    let mut bin: Vec<u8> = Vec::new();
    let mut json = String::from(
        r#"{"asset":{"version":"2.0","generator":"rage-tools-vi"},"scene":0,"scenes":[{"nodes":["#,
    );
    let mut views: Vec<String> = Vec::new();
    let mut accessors: Vec<String> = Vec::new();
    let mut nodes: Vec<String> = Vec::new();
    let mut meshes: Vec<String> = Vec::new();
    let mut mesh_index = 0usize;

    for mesh in &scene.meshes {
        let mut mesh_primitives: Vec<String> = Vec::new();
        for primitive in &mesh.primitives {
            if primitive.indices.is_empty() || primitive.vertices.is_empty() {
                continue;
            }
            let attributes = accessors.len();
            push_accessor(
                &mut bin,
                &mut views,
                &mut accessors,
                Accessor {
                    kind: "VEC3",
                    component: 5126,
                    count: primitive.vertices.len(),
                    min_max: Some(positions_bounds(primitive)),
                    bytes: primitive
                        .vertices
                        .iter()
                        .flat_map(|v| v.position.iter().flat_map(|f| f.to_le_bytes()))
                        .collect(),
                },
            );
            push_accessor(
                &mut bin,
                &mut views,
                &mut accessors,
                Accessor {
                    kind: "VEC3",
                    component: 5126,
                    count: primitive.vertices.len(),
                    min_max: None,
                    bytes: primitive
                        .vertices
                        .iter()
                        .flat_map(|v| v.normal.iter().flat_map(|f| f.to_le_bytes()))
                        .collect(),
                },
            );
            push_accessor(
                &mut bin,
                &mut views,
                &mut accessors,
                Accessor {
                    kind: "VEC2",
                    component: 5126,
                    count: primitive.vertices.len(),
                    min_max: None,
                    bytes: primitive
                        .vertices
                        .iter()
                        .flat_map(|v| v.uv.iter().flat_map(|f| f.to_le_bytes()))
                        .collect(),
                },
            );
            let joints = accessors.len();
            push_accessor(
                &mut bin,
                &mut views,
                &mut accessors,
                Accessor {
                    kind: "VEC4",
                    component: 5123,
                    count: primitive.vertices.len(),
                    min_max: None,
                    bytes: primitive
                        .vertices
                        .iter()
                        .flat_map(|v| v.joints.iter().flat_map(|j| j.to_le_bytes()))
                        .collect(),
                },
            );
            push_accessor(
                &mut bin,
                &mut views,
                &mut accessors,
                Accessor {
                    kind: "VEC4",
                    component: 5126,
                    count: primitive.vertices.len(),
                    min_max: None,
                    bytes: primitive
                        .vertices
                        .iter()
                        .flat_map(|v| v.weights.iter().flat_map(|w| w.to_le_bytes()))
                        .collect(),
                },
            );
            let indices = accessors.len();
            push_accessor(
                &mut bin,
                &mut views,
                &mut accessors,
                Accessor {
                    kind: "SCALAR",
                    component: 5125,
                    count: primitive.indices.len(),
                    min_max: None,
                    bytes: primitive
                        .indices
                        .iter()
                        .flat_map(|i| i.to_le_bytes())
                        .collect(),
                },
            );
            mesh_primitives.push(format!(
                r#"{{"attributes":{{"POSITION":{attributes},"NORMAL":{},"TEXCOORD_0":{},"JOINTS_0":{joints},"WEIGHTS_0":{}}},"indices":{indices},"material":{}}}"#,
                attributes + 1,
                attributes + 2,
                joints + 1,
                primitive.material
            ));
        }
        if mesh_primitives.is_empty() {
            continue;
        }
        meshes.push(format!(r#"{{"name":"{}","primitives":[{}]}}"#, mesh.name, mesh_primitives.join(",")));
        nodes.push(format!(r#"{{"mesh":{mesh_index},"name":"{}"}}"#, mesh.name));
        mesh_index += 1;
    }

    // Materials: name only; a material's texture is written beside it later.
    let materials: Vec<String> = scene
        .materials
        .iter()
        .map(|m| format!(r#"{{"name":"{}","pbrMetallicRoughness":{{"metallicFactor":0.0}}}}"#, m.name))
        .collect();

    json.push_str(&nodes.join(","));
    json.push_str(r#"]}],"#);
    json.push_str(&format!(r#""nodes":[{}],"#, nodes.join(",")));
    json.push_str(&format!(r#""meshes":[{}],"#, meshes.join(",")));
    json.push_str(&format!(r#""accessors":[{}],"#, accessors.join(",")));
    json.push_str(&format!(r#""bufferViews":[{}],"#, views.join(",")));
    json.push_str(&format!(
        r#""buffers":[{{"byteLength":{},"uri":"{stem}.bin"}}],"#,
        bin.len()
    ));
    json.push_str(&format!(r#""materials":[{}]"#, materials.join(",")));
    json.push('}');

    std::fs::write(format!("{stem}.bin"), &bin)?;
    std::fs::write(format!("{stem}.gltf"), &json)?;
    Ok(Written {
        json: json.len(),
        bin: bin.len(),
        primitives: scene.meshes.iter().map(|m| m.primitives.len()).sum(),
    })
}

struct Accessor {
    kind: &'static str,
    component: u32,
    count: usize,
    min_max: Option<([f32; 3], [f32; 3])>,
    bytes: Vec<u8>,
}

fn push_accessor(
    bin: &mut Vec<u8>,
    views: &mut Vec<String>,
    accessors: &mut Vec<String>,
    accessor: Accessor,
) {
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let offset = bin.len();
    bin.extend_from_slice(&accessor.bytes);
    views.push(format!(
        r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{}}}"#,
        accessor.bytes.len()
    ));
    let min_max = match accessor.min_max {
        Some((min, max)) => format!(
            r#","min":[{},{},{}],"max":[{},{},{}]"#,
            min[0], min[1], min[2], max[0], max[1], max[2]
        ),
        None => String::new(),
    };
    accessors.push(format!(
        r#"{{"bufferView":{},"componentType":{},"count":{},"type":"{}"{min_max}}}"#,
        views.len() - 1,
        accessor.component,
        accessor.count,
        accessor.kind
    ));
}

fn positions_bounds(primitive: &crate::Primitive) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for vertex in &primitive.vertices {
        for axis in 0..3 {
            min[axis] = min[axis].min(vertex.position[axis]);
            max[axis] = max[axis].max(vertex.position[axis]);
        }
    }
    (min, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mesh, Primitive, Vertex};

    fn triangle() -> Scene {
        let mut scene = Scene::default();
        scene.meshes.push(Mesh {
            name: "one".into(),
            primitives: vec![Primitive {
                vertices: vec![
                    Vertex { position: [0.0, 0.0, 0.0], ..Default::default() },
                    Vertex { position: [1.0, 0.0, 0.0], ..Default::default() },
                    Vertex { position: [0.0, 1.0, 0.0], ..Default::default() },
                ],
                indices: vec![0, 1, 2],
                material: 0,
            }],
        });
        scene
    }

    #[test]
    fn a_triangle_becomes_two_files_that_describe_it() {
        let dir = std::env::temp_dir().join(format!("rage-scene-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stem = dir.join("one");
        let written = write(&triangle(), stem.to_str().unwrap()).unwrap();
        assert_eq!(written.primitives, 1);
        // 3 vertices x (12 position + 12 normal + 8 uv + 8 joints + 16 weights) + 12 indices
        assert_eq!(written.bin, 3 * 56 + 12);
        let json = std::fs::read_to_string(stem.with_extension("gltf")).unwrap();
        assert!(json.contains(r#""uri":"#));
        assert!(json.contains(r#""min":[0,0,0],"max":[1,1,0]"#), "positions bounds");
        assert!(json.contains(r#""count":3"#));
        assert!(json.contains(r#""count":3"#));
        let bin = std::fs::read(stem.with_extension("bin")).unwrap();
        assert_eq!(bin.len(), written.bin);
        std::fs::remove_dir_all(&dir).ok();
    }
}
