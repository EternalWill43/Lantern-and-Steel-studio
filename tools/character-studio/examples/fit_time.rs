use character_studio::assets::AssetPack;
use character_studio::equipment_studio::*;
use character_studio::rigid_armor::FITTED;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Instant;
fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pack = AssetPack::load(
        &PathBuf::from(std::env::var_os("CHARACTER_STUDIO_MPFB_DATA").unwrap()),
        Some(&root.join("art/lab/character-studio/custom_targets")),
    )
    .unwrap();
    for mode in ["off", "clips"] {
        let mut s =
            EquipmentSession::from_character(&pack, OWNER_CHARACTER_TEXT, "o", PathBuf::new())
                .unwrap();
        let mut put = |slot: &str, text: &str| {
            let mut r: Value = serde_json::from_str(text).unwrap();
            for c in r["components"].as_array_mut().unwrap() {
                if c["geometry"]["type"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("tailored_"))
                {
                    c["geometry"]["motion_fit"] = json!({"mode":mode});
                }
            }
            let t = Instant::now();
            s.set_piece(
                &pack,
                serde_json::from_value(
                    json!({"slot":slot,"recipe_text":r.to_string(),"equipped":true}),
                )
                .unwrap(),
            )
            .unwrap();
            eprintln!("{mode} {slot} {:.2}s", t.elapsed().as_secs_f64());
            s.compiled[slot].validation["motion_fit"].clone()
        };
        for (slot, text) in TAILORED[..1].iter().chain(&LOWER).chain(&ARMS) {
            let r = put(slot, text);
            eprintln!("   {r}");
        }
        if mode == "clips" && std::env::var_os("PL").is_some() {
            for (slot, text) in FITTED {
                put(slot, text);
            }
            for (slot, _) in FITTED {
                for c in &s.compiled[slot].output.components {
                    eprintln!(
                        "{} {}",
                        c.id,
                        c.body_aware
                            .as_ref()
                            .map(|b| b.to_string())
                            .unwrap_or_default()
                    );
                }
            }
        }
    }
}
