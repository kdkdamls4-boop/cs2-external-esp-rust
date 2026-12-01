use bytemuck::{Pod, Zeroable};

use super::types::Vec3;

#[repr(usize)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum BoneId {
    Origin = 0,
    Pelvis = 1,
    Spine0 = 2,
    Spine1 = 3,
    Spine2 = 4,
    Neck = 6,
    Head = 7,
    ShoulderL = 9,
    ElbowL = 10,
    HandL = 11,
    ShoulderR = 13,
    ElbowR = 14,
    HandR = 15,
    HipL = 17,
    KneeL = 18,
    FootHeelL = 19,
    HipR = 20,
    KneeR = 21,
    FootHeelR = 22,
    Chest = 23,
}

/// Skeleton bone pairs used for ESP bone rendering.
pub const BONE_CONNECTIONS: [(usize, usize); 17] = [
    // Spine
    (BoneId::Pelvis as usize, BoneId::Spine1 as usize),
    (BoneId::Spine1 as usize, BoneId::Spine2 as usize),
    (BoneId::Spine2 as usize, BoneId::Chest as usize),
    (BoneId::Chest as usize, BoneId::Neck as usize),
    (BoneId::Neck as usize, BoneId::Head as usize),
    // Left arm
    (BoneId::Neck as usize, BoneId::ShoulderL as usize),
    (BoneId::ShoulderL as usize, BoneId::ElbowL as usize),
    (BoneId::ElbowL as usize, BoneId::HandL as usize),
    // Right arm
    (BoneId::Neck as usize, BoneId::ShoulderR as usize),
    (BoneId::ShoulderR as usize, BoneId::ElbowR as usize),
    (BoneId::ElbowR as usize, BoneId::HandR as usize),
    // Left leg
    (BoneId::Pelvis as usize, BoneId::HipL as usize),
    (BoneId::HipL as usize, BoneId::KneeL as usize),
    (BoneId::KneeL as usize, BoneId::FootHeelL as usize),
    // Right leg
    (BoneId::Pelvis as usize, BoneId::HipR as usize),
    (BoneId::HipR as usize, BoneId::KneeR as usize),
    (BoneId::KneeR as usize, BoneId::FootHeelR as usize),
];

/// Raw 32-byte bone entry in CS2 `CModelState` bone array.
#[repr(C)]
#[derive(Debug, Default, Copy, Clone, Pod, Zeroable)]
pub struct RawBoneData {
    pub pos: Vec3,
    pub pad: [u8; 0x14],
}
