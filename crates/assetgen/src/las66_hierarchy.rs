//! Canonical LAS Humanoid v1 (LAS66) joint names, parents and roles.
//! Generated from tools/character-studio/assets/rig/las_mixamo_female_v1.json (schema v1).
pub struct Las66Joint {
    pub name: &'static str,
    pub parent: Option<&'static str>,
    pub role: &'static str,
}
/// A rigid pivot between two LAS66 joints, for armor over a ball joint. It
/// hangs from `base`, sits where `driver` sits, and turns by `share` of the
/// driver's rotation. Deriving it from posed joints keeps it a solid
/// transform; blending skin matrices would shrink the plate instead. The
/// LAS66 hierarchy itself is unchanged.
pub struct EquipmentPivot {
    pub name: &'static str,
    pub base: &'static str,
    pub driver: &'static str,
    pub share: f64,
}
/// Joint palettes that carry equipment list these after the LAS66 joints.
pub const EQUIPMENT_PIVOTS: [EquipmentPivot; 2] = [
    EquipmentPivot {
        name: "las_equip.LeftShoulderPivot",
        base: "mixamorig:LeftShoulder",
        driver: "mixamorig:LeftArm",
        share: 0.7,
    },
    EquipmentPivot {
        name: "las_equip.RightShoulderPivot",
        base: "mixamorig:RightShoulder",
        driver: "mixamorig:RightArm",
        share: 0.7,
    },
];
pub const LAS66_JOINTS: &[Las66Joint] = &[
    Las66Joint {
        name: "las_motion_root",
        parent: None,
        role: "motion_root",
    },
    Las66Joint {
        name: "mixamorig:Hips",
        parent: Some("las_motion_root"),
        role: "pelvis",
    },
    Las66Joint {
        name: "mixamorig:Spine",
        parent: Some("mixamorig:Hips"),
        role: "spine_01",
    },
    Las66Joint {
        name: "mixamorig:Spine1",
        parent: Some("mixamorig:Spine"),
        role: "spine_02",
    },
    Las66Joint {
        name: "mixamorig:Spine2",
        parent: Some("mixamorig:Spine1"),
        role: "chest",
    },
    Las66Joint {
        name: "mixamorig:Neck",
        parent: Some("mixamorig:Spine2"),
        role: "neck_01",
    },
    Las66Joint {
        name: "mixamorig:Head",
        parent: Some("mixamorig:Neck"),
        role: "head",
    },
    Las66Joint {
        name: "mixamorig:HeadTop_End",
        parent: Some("mixamorig:Head"),
        role: "head_top_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:LeftShoulder",
        parent: Some("mixamorig:Spine2"),
        role: "clavicle",
    },
    Las66Joint {
        name: "mixamorig:LeftArm",
        parent: Some("mixamorig:LeftShoulder"),
        role: "upper_arm",
    },
    Las66Joint {
        name: "mixamorig:LeftForeArm",
        parent: Some("mixamorig:LeftArm"),
        role: "forearm",
    },
    Las66Joint {
        name: "mixamorig:LeftHand",
        parent: Some("mixamorig:LeftForeArm"),
        role: "hand",
    },
    Las66Joint {
        name: "mixamorig:LeftHandThumb1",
        parent: Some("mixamorig:LeftHand"),
        role: "thumb_01",
    },
    Las66Joint {
        name: "mixamorig:LeftHandThumb2",
        parent: Some("mixamorig:LeftHandThumb1"),
        role: "thumb_02",
    },
    Las66Joint {
        name: "mixamorig:LeftHandThumb3",
        parent: Some("mixamorig:LeftHandThumb2"),
        role: "thumb_03",
    },
    Las66Joint {
        name: "mixamorig:LeftHandThumb4",
        parent: Some("mixamorig:LeftHandThumb3"),
        role: "thumb_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:LeftHandIndex1",
        parent: Some("mixamorig:LeftHand"),
        role: "index_01",
    },
    Las66Joint {
        name: "mixamorig:LeftHandIndex2",
        parent: Some("mixamorig:LeftHandIndex1"),
        role: "index_02",
    },
    Las66Joint {
        name: "mixamorig:LeftHandIndex3",
        parent: Some("mixamorig:LeftHandIndex2"),
        role: "index_03",
    },
    Las66Joint {
        name: "mixamorig:LeftHandIndex4",
        parent: Some("mixamorig:LeftHandIndex3"),
        role: "index_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:LeftHandMiddle1",
        parent: Some("mixamorig:LeftHand"),
        role: "middle_01",
    },
    Las66Joint {
        name: "mixamorig:LeftHandMiddle2",
        parent: Some("mixamorig:LeftHandMiddle1"),
        role: "middle_02",
    },
    Las66Joint {
        name: "mixamorig:LeftHandMiddle3",
        parent: Some("mixamorig:LeftHandMiddle2"),
        role: "middle_03",
    },
    Las66Joint {
        name: "mixamorig:LeftHandMiddle4",
        parent: Some("mixamorig:LeftHandMiddle3"),
        role: "middle_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:LeftHandRing1",
        parent: Some("mixamorig:LeftHand"),
        role: "ring_01",
    },
    Las66Joint {
        name: "mixamorig:LeftHandRing2",
        parent: Some("mixamorig:LeftHandRing1"),
        role: "ring_02",
    },
    Las66Joint {
        name: "mixamorig:LeftHandRing3",
        parent: Some("mixamorig:LeftHandRing2"),
        role: "ring_03",
    },
    Las66Joint {
        name: "mixamorig:LeftHandRing4",
        parent: Some("mixamorig:LeftHandRing3"),
        role: "ring_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:LeftHandPinky1",
        parent: Some("mixamorig:LeftHand"),
        role: "pinky_01",
    },
    Las66Joint {
        name: "mixamorig:LeftHandPinky2",
        parent: Some("mixamorig:LeftHandPinky1"),
        role: "pinky_02",
    },
    Las66Joint {
        name: "mixamorig:LeftHandPinky3",
        parent: Some("mixamorig:LeftHandPinky2"),
        role: "pinky_03",
    },
    Las66Joint {
        name: "mixamorig:LeftHandPinky4",
        parent: Some("mixamorig:LeftHandPinky3"),
        role: "pinky_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:RightShoulder",
        parent: Some("mixamorig:Spine2"),
        role: "clavicle",
    },
    Las66Joint {
        name: "mixamorig:RightArm",
        parent: Some("mixamorig:RightShoulder"),
        role: "upper_arm",
    },
    Las66Joint {
        name: "mixamorig:RightForeArm",
        parent: Some("mixamorig:RightArm"),
        role: "forearm",
    },
    Las66Joint {
        name: "mixamorig:RightHand",
        parent: Some("mixamorig:RightForeArm"),
        role: "hand",
    },
    Las66Joint {
        name: "mixamorig:RightHandThumb1",
        parent: Some("mixamorig:RightHand"),
        role: "thumb_01",
    },
    Las66Joint {
        name: "mixamorig:RightHandThumb2",
        parent: Some("mixamorig:RightHandThumb1"),
        role: "thumb_02",
    },
    Las66Joint {
        name: "mixamorig:RightHandThumb3",
        parent: Some("mixamorig:RightHandThumb2"),
        role: "thumb_03",
    },
    Las66Joint {
        name: "mixamorig:RightHandThumb4",
        parent: Some("mixamorig:RightHandThumb3"),
        role: "thumb_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:RightHandIndex1",
        parent: Some("mixamorig:RightHand"),
        role: "index_01",
    },
    Las66Joint {
        name: "mixamorig:RightHandIndex2",
        parent: Some("mixamorig:RightHandIndex1"),
        role: "index_02",
    },
    Las66Joint {
        name: "mixamorig:RightHandIndex3",
        parent: Some("mixamorig:RightHandIndex2"),
        role: "index_03",
    },
    Las66Joint {
        name: "mixamorig:RightHandIndex4",
        parent: Some("mixamorig:RightHandIndex3"),
        role: "index_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:RightHandMiddle1",
        parent: Some("mixamorig:RightHand"),
        role: "middle_01",
    },
    Las66Joint {
        name: "mixamorig:RightHandMiddle2",
        parent: Some("mixamorig:RightHandMiddle1"),
        role: "middle_02",
    },
    Las66Joint {
        name: "mixamorig:RightHandMiddle3",
        parent: Some("mixamorig:RightHandMiddle2"),
        role: "middle_03",
    },
    Las66Joint {
        name: "mixamorig:RightHandMiddle4",
        parent: Some("mixamorig:RightHandMiddle3"),
        role: "middle_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:RightHandRing1",
        parent: Some("mixamorig:RightHand"),
        role: "ring_01",
    },
    Las66Joint {
        name: "mixamorig:RightHandRing2",
        parent: Some("mixamorig:RightHandRing1"),
        role: "ring_02",
    },
    Las66Joint {
        name: "mixamorig:RightHandRing3",
        parent: Some("mixamorig:RightHandRing2"),
        role: "ring_03",
    },
    Las66Joint {
        name: "mixamorig:RightHandRing4",
        parent: Some("mixamorig:RightHandRing3"),
        role: "ring_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:RightHandPinky1",
        parent: Some("mixamorig:RightHand"),
        role: "pinky_01",
    },
    Las66Joint {
        name: "mixamorig:RightHandPinky2",
        parent: Some("mixamorig:RightHandPinky1"),
        role: "pinky_02",
    },
    Las66Joint {
        name: "mixamorig:RightHandPinky3",
        parent: Some("mixamorig:RightHandPinky2"),
        role: "pinky_03",
    },
    Las66Joint {
        name: "mixamorig:RightHandPinky4",
        parent: Some("mixamorig:RightHandPinky3"),
        role: "pinky_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:LeftUpLeg",
        parent: Some("mixamorig:Hips"),
        role: "thigh",
    },
    Las66Joint {
        name: "mixamorig:LeftLeg",
        parent: Some("mixamorig:LeftUpLeg"),
        role: "shin",
    },
    Las66Joint {
        name: "mixamorig:LeftFoot",
        parent: Some("mixamorig:LeftLeg"),
        role: "foot",
    },
    Las66Joint {
        name: "mixamorig:LeftToeBase",
        parent: Some("mixamorig:LeftFoot"),
        role: "toe",
    },
    Las66Joint {
        name: "mixamorig:LeftToe_End",
        parent: Some("mixamorig:LeftToeBase"),
        role: "toe_tip_observation_marker",
    },
    Las66Joint {
        name: "mixamorig:RightUpLeg",
        parent: Some("mixamorig:Hips"),
        role: "thigh",
    },
    Las66Joint {
        name: "mixamorig:RightLeg",
        parent: Some("mixamorig:RightUpLeg"),
        role: "shin",
    },
    Las66Joint {
        name: "mixamorig:RightFoot",
        parent: Some("mixamorig:RightLeg"),
        role: "foot",
    },
    Las66Joint {
        name: "mixamorig:RightToeBase",
        parent: Some("mixamorig:RightFoot"),
        role: "toe",
    },
    Las66Joint {
        name: "mixamorig:RightToe_End",
        parent: Some("mixamorig:RightToeBase"),
        role: "toe_tip_observation_marker",
    },
];
