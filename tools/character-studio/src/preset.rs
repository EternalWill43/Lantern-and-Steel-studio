use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA_VERSION: u32 = 1;
pub const API_VERSION: u32 = 1;
pub const MPFB_PACK_LABEL: &str = "hm08-mpfb2.0.18";
pub const LOOK_SKIN: &str = "skin";
pub const LOOK_CLAY: &str = "clay";
pub const LOOK_DEEP: &str = "deep";

pub fn pigment(key: &str) -> Option<std::path::PathBuf> {
    let file = match key {
        "skin" => "deep_skin.jpg",
        "eyes" => "deep_eyes.png",
        _ => return None,
    };
    Some(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(file),
    )
}
pub const PREVIEW_UNDERGARMENT_PART: &str = "basic_undergarment_preview";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RaceWeights {
    pub asian: f64,
    pub caucasian: f64,
    pub african: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MacroProfile {
    pub gender: f64,
    pub age: f64,
    pub muscle: f64,
    pub weight: f64,
    pub proportions: f64,
    pub height: f64,
    pub cupsize: f64,
    pub firmness: f64,
    pub race: RaceWeights,
}

impl MacroProfile {
    pub fn fixed_adult_female() -> Self {
        let third = 1.0 / 3.0;
        Self {
            gender: 0.0,
            age: 0.5,
            muscle: 0.5,
            weight: 0.5,
            proportions: 0.5,
            height: 0.5,
            cupsize: 0.5,
            firmness: 0.5,
            race: RaceWeights {
                asian: third,
                caucasian: third,
                african: third,
            },
        }
    }

    pub fn adult_male() -> Self {
        let mut p = Self::fixed_adult_female();
        p.gender = 1.0;
        p
    }

    /// Phase C resolves the actual MPFB macro metadata. Adult presets use the
    /// young-to-old adult age range (0.5..1.0); child/baby ages remain outside
    /// this first-tool scope instead of being mislabeled as adults.
    pub fn validate_adult(&self) -> Result<(), String> {
        let bounds: [(&str, f64, f64, f64); 8] = [
            ("gender", self.gender, 0.0, 1.0),
            ("age", self.age, 0.5, 1.0),
            ("muscle", self.muscle, 0.0, 1.0),
            ("weight", self.weight, 0.0, 1.0),
            ("proportions", self.proportions, 0.0, 1.0),
            ("height", self.height, 0.0, 1.0),
            ("cupsize", self.cupsize, 0.0, 1.0),
            ("firmness", self.firmness, 0.0, 1.0),
        ];
        for (name, value, lo, hi) in bounds {
            if !value.is_finite() || value < lo - 1e-9 || value > hi + 1e-9 {
                return Err(format!(
                    "macro.{name}={value} is outside the supported adult range [{lo}, {hi}]"
                ));
            }
        }
        for (name, value) in [
            ("race.asian", self.race.asian),
            ("race.caucasian", self.race.caucasian),
            ("race.african", self.race.african),
        ] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(format!(
                    "macro.{name}={value} is outside the supported range [0, 1]"
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Materials {
    #[serde(default = "default_skin_srgb")]
    pub skin_srgb: String,
    #[serde(default = "default_eye_srgb")]
    pub eyes_srgb: String,
    #[serde(default = "default_look")]
    pub look: String,
}

pub fn default_skin_srgb() -> String {
    "#C8A590".to_string()
}

pub fn default_eye_srgb() -> String {
    "#D9D3C7".to_string()
}

pub fn default_look() -> String {
    LOOK_SKIN.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CharacterState {
    pub schema_version: u32,
    pub asset_pack: String,
    pub topology_sha256: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default = "default_macro")]
    #[serde(rename = "macro")]
    pub macro_profile: MacroProfile,
    #[serde(default)]
    pub detail: BTreeMap<String, f64>,
    #[serde(default = "default_materials")]
    pub materials: Materials,
    #[serde(default)]
    pub parts: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub rig: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamics: Option<crate::secondary::SecondaryConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloth: Option<crate::cloth::ClothConfig>,
}

fn default_macro() -> MacroProfile {
    MacroProfile::fixed_adult_female()
}

fn default_materials() -> Materials {
    Materials {
        skin_srgb: default_skin_srgb(),
        eyes_srgb: default_eye_srgb(),
        look: default_look(),
    }
}

fn make_preset(
    asset_pack: &str,
    topology_sha256: &str,
    name: &str,
    preset: &str,
    macro_profile: MacroProfile,
    detail: BTreeMap<String, f64>,
    skin_srgb: &str,
) -> CharacterState {
    CharacterState {
        schema_version: SCHEMA_VERSION,
        asset_pack: asset_pack.to_string(),
        topology_sha256: topology_sha256.to_string(),
        name: name.to_string(),
        preset: Some(preset.to_string()),
        macro_profile,
        detail,
        materials: Materials {
            skin_srgb: skin_srgb.to_string(),
            eyes_srgb: default_eye_srgb(),
            look: default_look(),
        },
        parts: BTreeMap::new(),
        rig: None,
        dynamics: None,
        cloth: None,
    }
}

fn elf_detail() -> BTreeMap<String, f64> {
    let mut detail = BTreeMap::new();
    detail.insert("custom/elf-ear-point:left".to_string(), 1.0);
    detail.insert("custom/elf-ear-point:right".to_string(), 1.0);
    detail
}

impl CharacterState {
    pub fn human_female(asset_pack: &str, topology_sha256: &str) -> Self {
        make_preset(
            asset_pack,
            topology_sha256,
            "Human female",
            "human_female",
            MacroProfile::fixed_adult_female(),
            BTreeMap::new(),
            "#C8A590",
        )
    }

    pub fn human_male(asset_pack: &str, topology_sha256: &str) -> Self {
        make_preset(
            asset_pack,
            topology_sha256,
            "Human male",
            "human_male",
            MacroProfile::adult_male(),
            BTreeMap::new(),
            "#C8A590",
        )
    }

    pub fn dark_elf_female(asset_pack: &str, topology_sha256: &str) -> Self {
        make_preset(
            asset_pack,
            topology_sha256,
            "Dark elf female",
            "dark_elf_female",
            MacroProfile::fixed_adult_female(),
            elf_detail(),
            "#566478",
        )
    }

    pub fn dark_elf_male(asset_pack: &str, topology_sha256: &str) -> Self {
        make_preset(
            asset_pack,
            topology_sha256,
            "Dark elf male",
            "dark_elf_male",
            MacroProfile::adult_male(),
            elf_detail(),
            "#566478",
        )
    }

    pub fn validate_identity(&self, asset_pack: &str, topology_sha256: &str) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported schema_version {}; expected {SCHEMA_VERSION}",
                self.schema_version
            ));
        }
        if self.asset_pack != asset_pack {
            return Err(format!(
                "character asset_pack '{}' does not match loaded pack '{asset_pack}'",
                self.asset_pack
            ));
        }
        if self.topology_sha256 != topology_sha256 {
            return Err(format!(
                "character topology_sha256 '{}' does not match loaded mesh '{topology_sha256}'",
                self.topology_sha256
            ));
        }
        if self.name.len() > 120 {
            return Err("name is longer than 120 characters".to_string());
        }
        Ok(())
    }
}

pub fn parse_hex_srgb(s: &str) -> Result<[f32; 3], String> {
    let bytes = s.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' {
        return Err("skin_srgb must be #RRGGBB".to_string());
    }
    let mut rgb = [0.0_f32; 3];
    for i in 0..3 {
        let hi = hex_nibble(bytes[1 + i * 2]).ok_or_else(|| format!("invalid hex colour '{s}'"))?;
        let lo = hex_nibble(bytes[2 + i * 2]).ok_or_else(|| format!("invalid hex colour '{s}'"))?;
        rgb[i] = ((hi * 16 + lo) as f32) / 255.0;
    }
    Ok(rgb)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
