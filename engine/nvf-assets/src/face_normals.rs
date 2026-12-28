//! The normals of a face whose vertices have moved (#8594, #9490). A FaceGen `.egm`
//! (nvforever `facegen.rs`) and the morphs of a talking face (`lips.rs`) give new positions and no
//! normals [documented: FaceGen SDK manual, "File Formats"], so with the file's normals a
//! moved face is lit as if it had not moved. Here each vertex's normal, and its tangent,
//! are turned as far as the surface round the vertex has turned [design].
//!
//! - **Turned, not made anew**: a vertex keeps what the file's normal says beyond the plain
//!   mean of its triangles. A vertex whose surroundings did not move keeps its normal bit
//!   for bit. The surface round a vertex is its triangles weighted by their area.
//! - **Seams inside a shape**: vertices at one place in the file whose normals agree within
//!   60 degrees (the two sides of a texture seam) are one point here: they take one turn, from
//!   the triangles of all of them, so equal normals stay equal.
//! - **Seams between shapes**: the points on an open edge of the shape (the neck, the lids,
//!   the lips) keep the file's normals, since the shape on the other side knows nothing of
//!   the turn. A head meets its body as it did before.
//!
//! What the original does is not known (observer check 8594-face-light-after-shaping).
//!
//! Test aid `NVF_FACE_NORMALS`: `file` keeps the file's normals everywhere, as before;
//! `shape` turns them for the face's shape and not while it talks; `log` turns them and
//! says for each shape made how far (`face normals: <model> shape <n>: ...`).

use bevy::math::{Quat, Vec3};
use bevy::mesh::{Mesh, PrimitiveTopology, VertexAttributeValues};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// The least cosine between the file's normals of two vertices at one place that are one
/// point (60 degrees) [design].
const ONE_POINT: f32 = 0.5;

/// What the test aid asks for (module notes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aid {
    None,
    File,
    Shape,
    Log,
}

pub fn aid() -> Aid {
    static AID: OnceLock<Aid> = OnceLock::new();
    *AID.get_or_init(|| match std::env::var("NVF_FACE_NORMALS").as_deref() {
        Ok("file") => Aid::File,
        Ok("shape") => Aid::Shape,
        Ok("log") => Aid::Log,
        _ => Aid::None,
    })
}

type Kept = HashMap<usize, (Weak<Mesh>, Option<Arc<FaceNormals>>)>;

/// [`FaceNormals::new`] of a model's shape, kept while the shape's mesh is: one head model
/// is the face of many actors.
pub fn of(cpu: &Arc<Mesh>) -> Option<Arc<FaceNormals>> {
    static KEPT: OnceLock<Mutex<Kept>> = OnceLock::new();
    let mut kept = KEPT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    let key = Arc::as_ptr(cpu) as usize;
    if let Some((mesh, normals)) = kept.get(&key) {
        // The same address can be another mesh's by now.
        if mesh.upgrade().is_some_and(|m| Arc::ptr_eq(&m, cpu)) {
            return normals.clone();
        }
    }
    kept.retain(|_, (mesh, _)| mesh.strong_count() > 0);
    let normals = FaceNormals::new(cpu).map(Arc::new);
    kept.insert(key, (Arc::downgrade(cpu), normals.clone()));
    normals
}

/// Give `mesh`, a copy of `cpu` whose vertices lie at `positions` for the actor's face
/// shape, the normals that go with them.
pub fn shape(cpu: &Arc<Mesh>, mesh: &mut Mesh, positions: &[[f32; 3]]) {
    if aid() == Aid::File {
        return;
    }
    if let Some(n) = of(cpu) {
        n.follow(mesh, positions);
    }
}

/// How a shape's normals follow its positions: its file's normals and tangents, and which
/// triangles lie round each point.
#[derive(Debug)]
pub struct FaceNormals {
    normals: Vec<[f32; 3]>,
    tangents: Option<Vec<[f32; 4]>>,
    /// The point of each vertex.
    point: Vec<u32>,
    /// The triangles that touch a point that can turn, by vertex.
    triangles: Vec<[u32; 3]>,
    /// The surface round each point in the file (area-weighted, not of length 1); zero for a
    /// point on an open edge.
    surface: Vec<Vec3>,
}

/// How far the normals of a shape were turned, in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turned {
    pub most: f32,
    pub mean: f32,
}

fn round(points: &[u32], triangles: &[[u32; 3]], positions: &[[f32; 3]], count: usize) -> Vec<Vec3> {
    let mut out = vec![Vec3::ZERO; count];
    for t in triangles {
        let [a, b, c] = t.map(|v| Vec3::from(positions[v as usize]));
        let n = (b - a).cross(c - a);
        for v in t {
            out[points[*v as usize] as usize] += n;
        }
    }
    out
}

impl FaceNormals {
    /// `None`: `mesh` is not a list of triangles with positions and normals.
    pub fn new(mesh: &Mesh) -> Option<FaceNormals> {
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return None;
        }
        let (Some(VertexAttributeValues::Float32x3(positions)), Some(VertexAttributeValues::Float32x3(normals))) = (mesh.attribute(Mesh::ATTRIBUTE_POSITION), mesh.attribute(Mesh::ATTRIBUTE_NORMAL)) else { return None };
        let tangents = match mesh.attribute(Mesh::ATTRIBUTE_TANGENT) {
            Some(VertexAttributeValues::Float32x4(t)) => Some(t.clone()),
            _ => None,
        };
        // The points at each place, each by its first vertex's normal.
        let mut places: HashMap<[u32; 3], Vec<(u32, Vec3)>> = HashMap::new();
        let mut points = 0u32;
        let mut point = Vec::with_capacity(positions.len());
        for (p, n) in positions.iter().zip(normals) {
            let n = Vec3::from(*n).normalize_or_zero();
            // + 0.0: -0 and 0 are one place.
            let here = places.entry(p.map(|c| (c + 0.0).to_bits())).or_default();
            let i = here.iter().find(|(_, m)| m.dot(n) > ONE_POINT).map(|(i, _)| *i).unwrap_or_else(|| {
                here.push((points, n));
                points += 1;
                points - 1
            });
            point.push(i);
        }
        let indices: Vec<usize> = mesh.indices()?.iter().collect();
        if indices.iter().any(|&i| i >= positions.len()) {
            return None;
        }
        let (corners, _) = indices.as_chunks::<3>();
        let mut triangles: Vec<[u32; 3]> = corners.iter().map(|t| t.map(|i| i as u32)).collect();
        triangles.retain(|t| {
            let [a, b, c] = t.map(|v| point[v as usize]);
            a != b && b != c && a != c
        });
        let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
        for t in &triangles {
            let [a, b, c] = t.map(|v| point[v as usize]);
            for (x, y) in [(a, b), (b, c), (c, a)] {
                *edges.entry((x.min(y), x.max(y))).or_default() += 1;
            }
        }
        let mut open = vec![false; points as usize];
        for ((a, b), _) in edges.into_iter().filter(|(_, n)| *n == 1) {
            open[a as usize] = true;
            open[b as usize] = true;
        }
        triangles.retain(|t| t.iter().any(|&v| !open[point[v as usize] as usize]));
        let mut surface = round(&point, &triangles, positions, points as usize);
        for (s, open) in surface.iter_mut().zip(open) {
            if open {
                *s = Vec3::ZERO;
            }
        }
        Some(FaceNormals { normals: normals.clone(), tangents, point, triangles, surface })
    }

    /// The turn of each point with the vertices at `positions`; `None`: none.
    fn turns(&self, positions: &[[f32; 3]]) -> Vec<Option<Quat>> {
        let now = round(&self.point, &self.triangles, positions, self.surface.len());
        self.surface
            .iter()
            .zip(now)
            .map(|(&was, now)| {
                if was == now {
                    return None;
                }
                Some(Quat::from_rotation_arc(was.try_normalize()?, now.try_normalize()?))
            })
            .collect()
    }

    /// Give `mesh`, a copy of the one this was made of whose vertices lie at `positions`,
    /// the normals and tangents that go with them.
    pub fn follow(&self, mesh: &mut Mesh, positions: &[[f32; 3]]) {
        if positions.len() != self.normals.len() {
            return;
        }
        let turns = self.turns(positions);
        let mut normals = self.normals.clone();
        for (n, &p) in normals.iter_mut().zip(&self.point) {
            if let Some(q) = turns[p as usize] {
                *n = (q * Vec3::from(*n)).to_array();
            }
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        if let Some(mut tangents) = self.tangents.clone() {
            for (t, &p) in tangents.iter_mut().zip(&self.point) {
                if let Some(q) = turns[p as usize] {
                    let [x, y, z, w] = *t;
                    *t = (q * Vec3::new(x, y, z)).extend(w).to_array();
                }
            }
            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
        }
    }

    /// How far the normals turn with the vertices at `positions`, over all points.
    pub fn turned(&self, positions: &[[f32; 3]]) -> Turned {
        let angles: Vec<f32> = self.turns(positions).into_iter().map(|q| q.map_or(0.0, |q| Quat::IDENTITY.angle_between(q).to_degrees())).collect();
        Turned { most: angles.iter().copied().fold(0.0, f32::max), mean: angles.iter().sum::<f32>() / angles.len().max(1) as f32 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::Indices;

    /// A flat sheet of `n` × `n` squares on x and y, facing +z, its middle column of vertices
    /// there twice (a texture seam) with the triangles of each side on their own copy.
    fn sheet(n: u32) -> Mesh {
        let at = |x: u32, y: u32, right: bool| {
            let base = y * (n + 2);
            base + x + u32::from(x > n / 2 || (x == n / 2 && right))
        };
        let mut positions = Vec::new();
        for y in 0..=n {
            for x in 0..=n {
                positions.push([x as f32, y as f32, 0.0]);
                if x == n / 2 {
                    positions.push([x as f32, y as f32, 0.0]);
                }
            }
        }
        let mut indices = Vec::new();
        for y in 0..n {
            for x in 0..n {
                let right = x >= n / 2;
                let [a, b, c, d] = [at(x, y, right), at(x + 1, y, right), at(x + 1, y + 1, right), at(x, y + 1, right)];
                indices.extend([a, b, c, a, c, d]);
            }
        }
        let count = positions.len();
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 0.0, 1.0]; count])
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0f32, 0.0, 0.0, -1.0]; count])
            .with_inserted_indices(Indices::U32(indices))
    }

    fn vec3s(mesh: &Mesh, a: bevy::mesh::MeshVertexAttribute) -> Vec<[f32; 3]> {
        let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute(a) else { panic!("no attribute") };
        v.clone()
    }

    fn tangents(mesh: &Mesh) -> Vec<[f32; 4]> {
        let Some(VertexAttributeValues::Float32x4(v)) = mesh.attribute(Mesh::ATTRIBUTE_TANGENT) else { panic!("no tangents") };
        v.clone()
    }

    #[test]
    fn a_sheet_tilted_by_its_shape_is_lit_as_tilted() {
        let mut mesh = sheet(6);
        let f = FaceNormals::new(&mesh).unwrap();
        let was = vec3s(&mesh, Mesh::ATTRIBUTE_POSITION);
        // Rises one for each step along x: 45 degrees.
        let now: Vec<[f32; 3]> = was.iter().map(|p| [p[0], p[1], p[0]]).collect();
        f.follow(&mut mesh, &now);
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let (normals, tangents) = (vec3s(&mesh, Mesh::ATTRIBUTE_NORMAL), tangents(&mesh));
        for (i, p) in was.iter().enumerate() {
            let edge = p[0] == 0.0 || p[0] == 6.0 || p[1] == 0.0 || p[1] == 6.0;
            let (n, t) = if edge { (Vec3::Z, Vec3::X) } else { (Vec3::new(-half, 0.0, half), Vec3::new(half, 0.0, half)) };
            assert!(Vec3::from(normals[i]).abs_diff_eq(n, 1e-5), "vertex {i} at {p:?}: {:?}", normals[i]);
            assert!(Vec3::from_slice(&tangents[i][..3]).abs_diff_eq(t, 1e-5) && tangents[i][3] == -1.0);
        }
        let turned = f.turned(&now);
        assert!((turned.most - 45.0).abs() < 0.01 && turned.mean > 10.0 && turned.mean < 45.0, "{turned:?}");
    }

    #[test]
    fn both_sides_of_a_texture_seam_keep_one_normal() {
        let mut mesh = sheet(6);
        let f = FaceNormals::new(&mesh).unwrap();
        let was = vec3s(&mesh, Mesh::ATTRIBUTE_POSITION);
        // A ridge along the seam that is steeper on one side, so each side alone would
        // turn its copy its own way.
        let now: Vec<[f32; 3]> = was.iter().map(|p| [p[0], p[1], if p[0] < 3.0 { p[0] * 0.5 } else { 1.5 - (p[0] - 3.0) * 2.0 + p[1] * 0.1 }]).collect();
        f.follow(&mut mesh, &now);
        let normals = vec3s(&mesh, Mesh::ATTRIBUTE_NORMAL);
        let mut seam = 0;
        for i in 1..was.len() {
            if was[i] == was[i - 1] {
                assert_eq!(normals[i], normals[i - 1], "at {:?}", was[i]);
                seam += 1;
            }
        }
        assert_eq!(seam, 7);
        assert!(normals.iter().any(|n| *n != [0.0, 0.0, 1.0]));
    }

    #[test]
    fn what_did_not_move_keeps_its_normal_bit_for_bit() {
        let mut mesh = sheet(8);
        // Normals of its own, not the mean of its triangles, and not quite of length 1.
        let own: Vec<[f32; 3]> = (0..mesh.count_vertices()).map(|_| [0.3, 0.1, 0.9]).collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, own.clone());
        let f = FaceNormals::new(&mesh).unwrap();
        let was = vec3s(&mesh, Mesh::ATTRIBUTE_POSITION);
        f.follow(&mut mesh, &was);
        assert_eq!(vec3s(&mesh, Mesh::ATTRIBUTE_NORMAL), own);
        assert_eq!(f.turned(&was), Turned { most: 0.0, mean: 0.0 });
        // One vertex rises: only its neighbours turn.
        let now: Vec<[f32; 3]> = was.iter().map(|p| if p[0] == 2.0 && p[1] == 2.0 { [2.0, 2.0, 1.0] } else { *p }).collect();
        f.follow(&mut mesh, &now);
        for ((n, o), p) in vec3s(&mesh, Mesh::ATTRIBUTE_NORMAL).iter().zip(&own).zip(&was) {
            let near = (p[0] - 2.0).abs() <= 1.0 && (p[1] - 2.0).abs() <= 1.0;
            assert!(near || n == o, "at {p:?}");
        }
    }

    #[test]
    fn a_sheet_drawn_from_both_sides_turns_each_side_its_own_way() {
        // The same squares once more, facing down.
        let up = sheet(4);
        let positions = vec3s(&up, Mesh::ATTRIBUTE_POSITION);
        let n = positions.len() as u32;
        let indices: Vec<u32> = up.indices().unwrap().iter().map(|i| i as u32).collect();
        let (corners, _) = indices.as_chunks::<3>();
        let both: Vec<u32> = indices.iter().copied().chain(corners.iter().flat_map(|t| [t[0] + n, t[2] + n, t[1] + n])).collect();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, [positions.clone(), positions.clone()].concat())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, [vec![[0.0f32, 0.0, 1.0]; n as usize], vec![[0.0, 0.0, -1.0]; n as usize]].concat())
            .with_inserted_indices(Indices::U32(both));
        let f = FaceNormals::new(&mesh).unwrap();
        let now: Vec<[f32; 3]> = vec3s(&mesh, Mesh::ATTRIBUTE_POSITION).iter().map(|p| [p[0], p[1], p[0]]).collect();
        f.follow(&mut mesh, &now);
        let normals = vec3s(&mesh, Mesh::ATTRIBUTE_NORMAL);
        for i in 0..n as usize {
            let (a, b) = (Vec3::from(normals[i]), Vec3::from(normals[i + n as usize]));
            assert!(a.abs_diff_eq(-b, 1e-5), "vertex {i}: {a} {b}");
        }
    }

    #[test]
    fn a_shape_is_looked_at_once_while_its_mesh_is_kept() {
        let mesh = Arc::new(sheet(2));
        let first = of(&mesh).unwrap();
        assert!(Arc::ptr_eq(&first, &of(&mesh).unwrap()));
        assert!(!Arc::ptr_eq(&first, &of(&Arc::new(sheet(2))).unwrap()));
    }

    #[test]
    fn a_mesh_without_normals_is_left_alone() {
        let mut mesh = sheet(2);
        mesh.remove_attribute(Mesh::ATTRIBUTE_NORMAL);
        assert!(FaceNormals::new(&mesh).is_none());
    }
}
