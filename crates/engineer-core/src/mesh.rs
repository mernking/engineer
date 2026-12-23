//! Mesh file loading (STL and OBJ) into plain triangle data.
//!
//! Loading is synchronous and format-detecting: STL may be binary or ASCII,
//! OBJ is text. The result is non-indexed triangles with per-face normals,
//! which every renderer can consume without further work.

use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    /// Three corners per triangle.
    pub positions: Vec<[f32; 3]>,
    /// One normal per corner (flat shading).
    pub normals: Vec<[f32; 3]>,
}

impl MeshData {
    pub fn triangle_count(&self) -> usize {
        self.positions.len() / 3
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    /// (min, max) corner of the axis-aligned bounds.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        if self.positions.is_empty() {
            return None;
        }
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in &self.positions {
            for axis in 0..3 {
                min[axis] = min[axis].min(p[axis]);
                max[axis] = max[axis].max(p[axis]);
            }
        }
        Some((min, max))
    }

    /// Radius of a sphere containing the mesh, about its bounds centre.
    pub fn bounding_radius(&self) -> f32 {
        match self.bounds() {
            Some((min, max)) => {
                let half = [
                    (max[0] - min[0]) * 0.5,
                    (max[1] - min[1]) * 0.5,
                    (max[2] - min[2]) * 0.5,
                ];
                (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt()
            }
            None => 0.0,
        }
    }
}

#[derive(Debug)]
pub enum MeshError {
    Io(std::io::Error),
    Unsupported(String),
    Parse(String),
}

impl std::fmt::Display for MeshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MeshError::Io(e) => write!(f, "could not read mesh file: {e}"),
            MeshError::Unsupported(m) => write!(f, "unsupported mesh: {m}"),
            MeshError::Parse(m) => write!(f, "could not parse mesh: {m}"),
        }
    }
}

impl std::error::Error for MeshError {}

impl From<std::io::Error> for MeshError {
    fn from(e: std::io::Error) -> Self {
        MeshError::Io(e)
    }
}

/// Load a mesh by extension (`.stl` / `.obj`, case-insensitive).
pub fn load_mesh(path: &Path) -> Result<MeshData, MeshError> {
    let bytes = std::fs::read(path)?;
    load_mesh_bytes(path, &bytes)
}

pub fn load_mesh_bytes(path: &Path, bytes: &[u8]) -> Result<MeshData, MeshError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "stl" => parse_stl(bytes),
        "obj" => {
            let text = String::from_utf8_lossy(bytes);
            parse_obj(&text)
        }
        other => Err(MeshError::Unsupported(format!(
            "'.{other}' files are not supported (use .stl or .obj)"
        ))),
    }
}

fn face_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len < 1e-12 {
        [0.0, 0.0, 1.0]
    } else {
        [n[0] / len, n[1] / len, n[2] / len]
    }
}

fn push_triangle(mesh: &mut MeshData, a: [f32; 3], b: [f32; 3], c: [f32; 3]) {
    let n = face_normal(a, b, c);
    mesh.positions.extend([a, b, c]);
    mesh.normals.extend([n, n, n]);
}

/// Parse an STL file, binary or ASCII.
pub fn parse_stl(bytes: &[u8]) -> Result<MeshData, MeshError> {
    if let Some(mesh) = parse_stl_binary(bytes) {
        return Ok(mesh);
    }
    parse_stl_ascii(bytes)
}

fn parse_stl_binary(bytes: &[u8]) -> Option<MeshData> {
    if bytes.len() < 84 {
        return None;
    }
    let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    if count == 0 || 84usize.checked_add(count.checked_mul(50)?)? != bytes.len() {
        return None;
    }
    let mut mesh = MeshData::default();
    let mut offset = 84;
    let f32_at = |i: usize| f32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    for _ in 0..count {
        // 12 floats: normal (stored, recomputed below for consistency), then
        // three vertices, then a 2-byte attribute count.
        let mut verts = [[0.0f32; 3]; 3];
        for v in 0..3 {
            for axis in 0..3 {
                verts[v][axis] = f32_at(offset + 12 + (v * 3 + axis) * 4);
            }
        }
        push_triangle(&mut mesh, verts[0], verts[1], verts[2]);
        offset += 50;
    }
    Some(mesh)
}

fn parse_stl_ascii(bytes: &[u8]) -> Result<MeshData, MeshError> {
    let text = String::from_utf8_lossy(bytes);
    let mut mesh = MeshData::default();
    let mut verts: Vec<[f32; 3]> = Vec::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() == Some("vertex") {
            let nums: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
            if nums.len() == 3 {
                verts.push([nums[0], nums[1], nums[2]]);
                if verts.len() == 3 {
                    push_triangle(&mut mesh, verts[0], verts[1], verts[2]);
                    verts.clear();
                }
            }
        }
    }
    if mesh.is_empty() {
        return Err(MeshError::Parse("no triangles found (not an STL file?)".to_string()));
    }
    Ok(mesh)
}

/// Parse a Wavefront OBJ file (`v`, `vn`, `f` with optional `vt`).
pub fn parse_obj(text: &str) -> Result<MeshData, MeshError> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut mesh = MeshData::default();

    let resolve = |index: i64, len: usize| -> Option<usize> {
        let idx = if index > 0 {
            index - 1
        } else if index < 0 {
            len as i64 + index
        } else {
            return None;
        };
        if idx >= 0 && (idx as usize) < len {
            Some(idx as usize)
        } else {
            None
        }
    };

    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let nums: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
                if nums.len() >= 3 {
                    positions.push([nums[0], nums[1], nums[2]]);
                }
            }
            Some("vn") => {
                let nums: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
                if nums.len() >= 3 {
                    normals.push([nums[0], nums[1], nums[2]]);
                }
            }
            Some("f") => {
                // Each corner is `v`, `v/vt`, `v//vn`, or `v/vt/vn`.
                let corners: Vec<(i64, Option<i64>)> = parts
                    .filter_map(|corner| {
                        let mut segs = corner.split('/');
                        let v: i64 = segs.next()?.parse().ok()?;
                        let vn = segs.nth(1).and_then(|s| s.parse().ok());
                        Some((v, vn))
                    })
                    .collect();
                if corners.len() < 3 {
                    continue;
                }
                let resolved: Vec<([f32; 3], Option<[f32; 3]>)> = corners
                    .iter()
                    .filter_map(|(v, vn)| {
                        let pi = resolve(*v, positions.len())?;
                        let n = vn.and_then(|idx| resolve(idx, normals.len())).map(|i| normals[i]);
                        Some((positions[pi], n))
                    })
                    .collect();
                if resolved.len() < 3 {
                    continue;
                }
                // Fan-triangulate polygons.
                for i in 1..resolved.len() - 1 {
                    let tri = [resolved[0], resolved[i], resolved[i + 1]];
                    let flat = face_normal(tri[0].0, tri[1].0, tri[2].0);
                    for (p, n) in tri {
                        mesh.positions.push(p);
                        mesh.normals.push(n.unwrap_or(flat));
                    }
                }
            }
            _ => {}
        }
    }

    if mesh.is_empty() {
        return Err(MeshError::Parse("no faces found (not an OBJ file?)".to_string()));
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_stl_parses_one_triangle() {
        let stl = "\
solid tri
 facet normal 0 0 1
  outer loop
   vertex 0 0 0
   vertex 1 0 0
   vertex 0 1 0
  endloop
 endfacet
endsolid tri
";
        let mesh = parse_stl(stl.as_bytes()).unwrap();
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.normals[0], [0.0, 0.0, 1.0]);
    }

    #[test]
    fn binary_stl_parses_one_triangle() {
        let mut bytes = vec![0u8; 80];
        bytes.extend_from_slice(&1u32.to_le_bytes());
        let floats: [f32; 12] = [
            0.0, 0.0, 2.0, // stored normal (ignored, recomputed)
            0.0, 0.0, 0.0, // v0
            2.0, 0.0, 0.0, // v1
            0.0, 2.0, 0.0, // v2
        ];
        for f in floats {
            bytes.extend_from_slice(&f.to_le_bytes());
        }
        bytes.extend_from_slice(&0u16.to_le_bytes());
        let mesh = parse_stl(&bytes).unwrap();
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.positions[1], [2.0, 0.0, 0.0]);
        assert_eq!(mesh.normals[0], [0.0, 0.0, 1.0]);
        let (min, max) = mesh.bounds().unwrap();
        assert_eq!(min, [0.0, 0.0, 0.0]);
        assert_eq!(max, [2.0, 2.0, 0.0]);
    }

    #[test]
    fn obj_with_normals_keeps_them() {
        let obj = "\
v 0 0 0
v 1 0 0
v 0 1 0
vn 0 0 -1
f 1//1 2//1 3//1
";
        let mesh = parse_obj(obj).unwrap();
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.normals[0], [0.0, 0.0, -1.0]);
    }

    #[test]
    fn obj_quads_fan_triangulate_and_negative_indices_work() {
        let obj = "\
v 0 0 0
v 1 0 0
v 1 1 0
v 0 1 0
f -4 -3 -2 -1
";
        let mesh = parse_obj(obj).unwrap();
        assert_eq!(mesh.triangle_count(), 2);
    }

    #[test]
    fn empty_input_is_an_error_not_empty_mesh() {
        assert!(parse_stl(b"hello").is_err());
        assert!(parse_obj("v 0 0 0\n").is_err());
    }
}
