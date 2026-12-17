//! The skeleton. The game finds the bones by name: an artist's model must keep these names.

use bevy_math::Vec3;

pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    /// Joint in the bind pose. Bones have no rotation of their own there.
    pub at: Vec3,
    /// Other end, for binding the skin.
    pub end: Vec3,
    /// Thickness of the flesh around it.
    pub radius: f32,
    /// Takes part in the binding of the body.
    pub flesh: bool,
}

pub struct Rig {
    pub bones: Vec<Bone>,
}

/// Joint numbers and their weights.
pub type Binding = [(u8, f32); 4];

pub fn rigid(bone: usize) -> Binding {
    [(bone as u8, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]
}

/// Number of horns in the crown.
pub const HORNS: usize = 6;

pub const PELVIS: Vec3 = Vec3::new(0.0, 47.0, 46.0);
pub const LOINS: Vec3 = Vec3::new(0.0, 60.0, 30.0);
pub const CHEST: Vec3 = Vec3::new(0.0, 78.0, 6.0);
pub const NECK: Vec3 = Vec3::new(0.0, 84.0, -18.0);
pub const HEAD: Vec3 = Vec3::new(0.0, 85.0, -38.0);
pub const SNOUT: Vec3 = Vec3::new(0.0, 74.0, -67.0);

/// Joints of the limbs, on the side `s` (-1 left, 1 right).
pub fn arm(s: f32) -> [Vec3; 4] {
    [
        Vec3::new(30.0 * s, 86.0, -2.0),
        Vec3::new(60.0 * s, 55.0, 9.0),
        Vec3::new(55.0 * s, 16.0, -14.0),
        Vec3::new(54.0 * s, 5.0, -29.0),
    ]
}

pub fn leg(s: f32) -> [Vec3; 4] {
    [
        Vec3::new(15.0 * s, 45.0, 46.0),
        Vec3::new(25.0 * s, 28.0, 32.0),
        Vec3::new(22.0 * s, 8.0, 48.0),
        Vec3::new(23.0 * s, 4.0, 37.0),
    ]
}

impl Rig {
    pub fn new(horns: &[Vec<Vec3>; HORNS], lures: &[Vec<Vec3>; HORNS]) -> Self {
        let mut rig = Self { bones: Vec::new() };
        let root = rig.add("root", None, Vec3::ZERO, Vec3::Y, 1.0, false);
        let pelvis = rig.add(
            "pelvis",
            Some(root),
            PELVIS,
            PELVIS + Vec3::Z * 8.0,
            15.0,
            true,
        );
        let loins = rig.add(
            "loins",
            Some(pelvis),
            LOINS,
            CHEST.lerp(LOINS, 0.4),
            19.0,
            true,
        );
        let chest = rig.add("chest", Some(loins), CHEST, NECK, 27.0, true);
        let neck = rig.add("neck", Some(chest), NECK, HEAD, 15.0, true);
        let head = rig.add("head", Some(neck), HEAD, HEAD.lerp(SNOUT, 0.3), 12.0, true);
        for (side, s) in [("l", -1.0), ("r", 1.0)] {
            let hinge = HEAD + Vec3::new(4.0 * s, 0.0, 2.0);
            rig.add(&format!("jaw_{side}"), Some(head), hinge, SNOUT, 8.0, false);
            let [shoulder, elbow, wrist, knuckles] = arm(s);
            let upper = rig.add(
                &format!("arm_{side}"),
                Some(chest),
                shoulder,
                elbow,
                14.0,
                true,
            );
            let fore = rig.add(
                &format!("forearm_{side}"),
                Some(upper),
                elbow,
                wrist,
                13.0,
                true,
            );
            rig.add(
                &format!("hand_{side}"),
                Some(fore),
                wrist,
                knuckles,
                10.0,
                true,
            );
            let [hip, knee, ankle, toes] = leg(s);
            let thigh = rig.add(
                &format!("thigh_{side}"),
                Some(pelvis),
                hip,
                knee,
                11.0,
                true,
            );
            let shin = rig.add(&format!("shin_{side}"), Some(thigh), knee, ankle, 7.5, true);
            rig.add(&format!("foot_{side}"), Some(shin), ankle, toes, 6.5, true);
        }
        for (i, (horn, lure)) in horns.iter().zip(lures).enumerate() {
            let n = i + 1;
            let half = horn[horn.len() / 2];
            let tip = horn[horn.len() - 1];
            let base = rig.add(&format!("horn_{n}"), Some(head), horn[0], half, 3.0, false);
            let mut last = rig.add(&format!("horn_{n}_tip"), Some(base), half, tip, 2.0, false);
            for (part, pair) in lure.windows(2).enumerate() {
                let name = format!("lure_{n}_{}", part + 1);
                last = rig.add(&name, Some(last), pair[0], pair[1], 1.0, false);
            }
        }
        rig
    }

    pub fn add(
        &mut self,
        name: &str,
        parent: Option<usize>,
        at: Vec3,
        end: Vec3,
        radius: f32,
        flesh: bool,
    ) -> usize {
        self.bones.push(Bone {
            name: name.into(),
            parent,
            at,
            end,
            radius,
            flesh,
        });
        self.bones.len() - 1
    }

    pub fn find(&self, name: &str) -> usize {
        self.bones
            .iter()
            .position(|bone| bone.name == name)
            .unwrap_or_else(|| panic!("no bone named {name}"))
    }

    /// Closeness to a bone, relative to its thickness.
    fn reach(&self, bone: usize, p: Vec3) -> f32 {
        let bone = &self.bones[bone];
        let axis = bone.end - bone.at;
        let t = ((p - bone.at).dot(axis) / axis.length_squared()).clamp(0.0, 1.0);
        p.distance(bone.at + axis * t) / bone.radius
    }

    /// Smooth binding to the closest bones of the body.
    pub fn bind(&self, p: Vec3) -> Binding {
        let mut near: Vec<(usize, f32)> = (0..self.bones.len())
            .filter(|i| self.bones[*i].flesh)
            .map(|i| (i, self.reach(i, p).max(0.05).powi(-7)))
            .collect();
        near.sort_by(|a, b| b.1.total_cmp(&a.1));
        near.truncate(4);
        let sum: f32 = near.iter().map(|(_, weight)| weight).sum();
        let mut binding = [(0, 0.0); 4];
        for (slot, (bone, weight)) in binding.iter_mut().zip(near) {
            *slot = (bone as u8, weight / sum);
        }
        binding
    }

    /// The bone that leads at this point.
    pub fn leader(&self, p: Vec3) -> usize {
        usize::from(self.bind(p)[0].0)
    }
}
