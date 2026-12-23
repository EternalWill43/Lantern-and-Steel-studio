//! MakeHuman/MPFB macro-target resolver.
//!
//! Written independently from the published target/macro metadata format.
//! Floating point interpolation mirrors the documented four-decimal rounding
//! and 0.01 macro-weight cutoff so the fixed adult-female profile matches the
//! MPFB 2.0.18 oracle.

use crate::preset::MacroProfile;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Deserialize)]
pub struct MacroConfig {
    pub macrotargets: HashMap<String, MacroTargetDef>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MacroTargetDef {
    #[allow(dead_code)]
    #[serde(default)]
    pub label: String,
    pub parts: Vec<MacroPart>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MacroPart {
    pub lowest: f64,
    pub highest: f64,
    pub low: String,
    pub high: String,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct MacroWeight {
    pub target: String,
    pub weight: f64,
}

#[derive(Clone, Debug)]
struct Component {
    name: String,
    weight: f64,
}

pub const DEFAULT_CUTOFF: f64 = 0.01;

pub fn load_macro_config(path: &Path) -> Result<MacroConfig> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read macro metadata {}", path.display()))?;
    serde_json::from_str(&text)
        .with_context(|| format!("invalid macro metadata {}", path.display()))
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round_ties_even() / 10000.0
}

fn interpolate_components(
    config: &MacroConfig,
    macro_name: &str,
    value: f64,
) -> Result<Vec<Component>> {
    let def = config
        .macrotargets
        .get(macro_name)
        .with_context(|| format!("macro metadata missing '{macro_name}'"))?;
    let mut out = Vec::new();
    for part in &def.parts {
        if value > part.lowest && value < part.highest {
            let pct = (value - part.lowest) / (part.highest - part.lowest);
            let low_w = round4(1.0 - pct);
            let high_w = round4(pct);
            if !part.low.is_empty() {
                out.push(Component {
                    name: part.low.clone(),
                    weight: round4(low_w),
                });
            }
            if !part.high.is_empty() {
                out.push(Component {
                    name: part.high.clone(),
                    weight: round4(high_w),
                });
            }
        }
    }
    Ok(out)
}

pub fn resolve_macro_stack(
    config: &MacroConfig,
    profile: &MacroProfile,
) -> Result<Vec<MacroWeight>> {
    let mut components: HashMap<String, Vec<Component>> = HashMap::new();
    let values = [
        ("gender", profile.gender),
        ("age", profile.age),
        ("muscle", profile.muscle),
        ("weight", profile.weight),
        ("proportions", profile.proportions),
        ("height", profile.height),
        ("cupsize", profile.cupsize),
        ("firmness", profile.firmness),
    ];
    for (name, value) in values {
        if !value.is_finite() {
            anyhow::bail!("non-finite macro.{name}");
        }
        components.insert(
            name.to_string(),
            interpolate_components(config, name, value)?,
        );
    }

    let cutoff = DEFAULT_CUTOFF;
    let mut targets = Vec::<MacroWeight>::new();
    let race = [
        ("asian", profile.race.asian),
        ("caucasian", profile.race.caucasian),
        ("african", profile.race.african),
    ];
    let age = &components["age"];
    let gender = &components["gender"];
    let muscle = &components["muscle"];
    let weight = &components["weight"];

    // race-gender-age
    for (race_name, race_weight) in race {
        if race_weight > 0.0001 {
            for a in age {
                for g in gender {
                    if g.name != "universal" {
                        let w = race_weight * g.weight * a.weight;
                        if w > cutoff {
                            targets.push(MacroWeight {
                                target: format!("macrodetails/{race_name}-{}-{}", g.name, a.name),
                                weight: w,
                            });
                        }
                    }
                }
            }
        }
    }

    // universal-gender-age-muscle-weight
    for g in gender {
        for a in age {
            for m in muscle {
                for w in weight {
                    let value = g.weight * a.weight * m.weight * w.weight;
                    if value > cutoff {
                        targets.push(MacroWeight {
                            target: format!(
                                "macrodetails/universal-{}-{}-{}-{}",
                                g.name, a.name, m.name, w.name
                            ),
                            weight: value,
                        });
                    }
                }
            }
        }
    }

    // gender-age-muscle-weight-height
    for g in gender {
        for a in age {
            for m in muscle {
                for w in weight {
                    for h in &components["height"] {
                        let value = g.weight * a.weight * m.weight * w.weight * h.weight;
                        if value > cutoff {
                            targets.push(MacroWeight {
                                target: format!(
                                    "macrodetails/height/{}-{}-{}-{}-{}",
                                    g.name, a.name, m.name, w.name, h.name
                                ),
                                weight: value,
                            });
                        }
                    }
                }
            }
        }
    }

    // gender-age-muscle-weight-cupsize-firmness (female only)
    for g in gender {
        if g.name == "female" {
            for a in age {
                for m in muscle {
                    for w in weight {
                        for c in &components["cupsize"] {
                            for f in &components["firmness"] {
                                let value = a.weight * m.weight * w.weight * c.weight * f.weight;
                                if value > cutoff {
                                    let name = format!(
                                        "breast/{}-{}-{}-{}-{}-{}",
                                        g.name, a.name, m.name, w.name, c.name, f.name
                                    );
                                    if !name.contains("averagecup-averagefirmness")
                                        && !name.contains("-baby-")
                                        && !name.contains("_baby_")
                                    {
                                        targets.push(MacroWeight {
                                            target: name,
                                            weight: value,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // gender-age-muscle-weight-proportions
    for g in gender {
        for a in age {
            for m in muscle {
                for w in weight {
                    for p in &components["proportions"] {
                        let value = g.weight * a.weight * m.weight * w.weight * p.weight;
                        if value > cutoff {
                            let name = format!(
                                "macrodetails/proportions/{}-{}-{}-{}-{}",
                                g.name, a.name, m.name, w.name, p.name
                            );
                            if !name.contains("-baby-") && !name.contains("_baby_") {
                                targets.push(MacroWeight {
                                    target: name,
                                    weight: value,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(targets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mpfb_macro_path() -> Option<PathBuf> {
        let base = std::env::var_os("CHARACTER_STUDIO_MPFB_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.vendor/mpfb/data")
            });
        let p = base.join("targets/macrodetails/macro.json");
        p.exists().then_some(p)
    }

    #[test]
    fn fixed_adult_female_matches_mpfb_stack() {
        let Some(path) = mpfb_macro_path() else {
            eprintln!("MPFB data unavailable; skipping macro metadata test");
            return;
        };
        let config = load_macro_config(&path).unwrap();
        let stack = resolve_macro_stack(&config, &MacroProfile::fixed_adult_female()).unwrap();
        let names: Vec<&str> = stack.iter().map(|m| m.target.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "macrodetails/asian-female-young",
                "macrodetails/caucasian-female-young",
                "macrodetails/african-female-young",
                "macrodetails/universal-female-young-averagemuscle-averageweight",
            ]
        );
        let expected = [
            0.3300666666666666,
            0.3300666666666666,
            0.3300666666666666,
            0.9902,
        ];
        for (m, e) in stack.iter().zip(expected) {
            assert!(
                (m.weight - e).abs() < 1e-12,
                "{} {} != {e}",
                m.target,
                m.weight
            );
        }
    }
}
