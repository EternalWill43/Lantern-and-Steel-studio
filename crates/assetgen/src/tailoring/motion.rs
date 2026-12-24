//! Recipe controls for the clip-aware garment correction. The generator only
//! validates them: poses belong to the caller that owns the rig and clips.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MotionFitMode {
    /// Clear the stored clip samples as well as the resting body.
    #[default]
    Clips,
    /// Keep the resting pattern exactly as constructed.
    Off,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct MotionFitSpec {
    pub mode: MotionFitMode,
    /// Skin gap kept in every sampled pose. The recipe's `clearance_mm`
    /// still applies at rest.
    pub clearance_mm: f64,
    /// Longest bind-space correction of any vertex.
    pub max_offset_mm: f64,
    /// How far a limb the garment does not cover, such as a passing hand, may
    /// press it inward. Zero ignores those contacts.
    pub press_mm: f64,
    /// Fraction of a neighbour's larger correction each vertex picks up per
    /// iteration. Higher spreads a correction over more of the panel.
    pub falloff: f64,
    pub iterations: u32,
    /// Clip ids to clear. Empty means every stored clip.
    pub clips: Vec<String>,
}

impl Default for MotionFitSpec {
    fn default() -> Self {
        Self {
            mode: MotionFitMode::Clips,
            clearance_mm: 1.,
            max_offset_mm: 25.,
            press_mm: 6.,
            falloff: 0.35,
            iterations: 48,
            clips: Vec::new(),
        }
    }
}

impl MotionFitSpec {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (0.0..=5.0).contains(&self.clearance_mm)
                && (0.0..=40.0).contains(&self.max_offset_mm)
                && (0.0..=15.0).contains(&self.press_mm)
                && (0.0..=0.9).contains(&self.falloff)
                && (1..=64).contains(&self.iterations),
            "invalid motion_fit: clearance 0–5, max offset 0–40, press 0–15 mm, falloff 0–0.9, iterations 1–64"
        );
        Ok(())
    }
}
