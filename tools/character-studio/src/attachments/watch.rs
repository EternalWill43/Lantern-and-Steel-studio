//! Ash Watch ironwork. Metres; the sword points along +Y. On the strapped
//! shield +X is up, +Y follows the forearm, +Z faces out.
use super::*;
use crate::equipment::{AttachmentFrame, CollisionProxy};

// The four swatches share one draw. Keep the boundary between materials on
// separate shells so no face interpolates across the atlas.
#[derive(Default)]
struct Forge {
    mesh: Geometry,
    tiles: Vec<usize>,
}

impl Forge {
    fn finish(&mut self, tile: usize) {
        self.tiles.resize(self.mesh.points.len(), tile);
    }
    fn stud(&mut self, center: V, r: f64) {
        let start = self.mesh.points.len();
        self.mesh.lathe(
            7,
            &[
                (-r * 0.4, 0.),
                (-r * 0.3, r),
                (r * 0.38, r * 0.84),
                (r * 0.72, 0.),
            ],
        );
        for p in &mut self.mesh.points[start..] {
            *p += center;
        }
        self.finish(2);
    }
}

fn sword() -> Forge {
    let mut f = Forge::default();
    // Slightly waisted leather grip, wire collars, faceted scent-stopper.
    f.mesh.lathe(
        12,
        &[
            (-0.012, 0.),
            (-0.011, 0.014),
            (0.041, 0.016),
            (0.118, 0.014),
            (0.122, 0.),
        ],
    );
    f.finish(1);
    f.mesh.lathe(
        8,
        &[
            (-0.059, 0.),
            (-0.056, 0.015),
            (-0.041, 0.024),
            (-0.031, 0.023),
            (-0.016, 0.015),
            (-0.014, 0.),
        ],
    );
    f.finish(3);
    for h in [-0.016, 0.114] {
        f.mesh.lathe(
            12,
            &[
                (h, 0.),
                (h, 0.016),
                (h + 0.002, 0.017),
                (h + 0.009, 0.017),
                (h + 0.011, 0.015),
                (h + 0.011, 0.),
            ],
        );
    }
    f.finish(2);
    for i in 0..12 {
        let h = -0.004 + i as f64 * 0.0096;
        let r = 0.0166 - (h - 0.04).abs() * 0.025;
        f.mesh.lathe(
            10,
            &[(h, r - 0.0018), (h + 0.0015, r), (h + 0.003, r - 0.0018)],
        );
    }
    f.finish(1);
    // Lenticular bevels flank a recessed fuller. Distal and profile taper.
    f.mesh.rings(
        [
            (0.124, 0.026, 0.0054),
            (0.17, 0.026, 0.005),
            (0.205, 0.023, 0.0046),
            (0.645, 0.016, 0.0035),
            (0.786, 0.012, 0.0028),
            (0.874, 0., 0.),
        ]
        .map(|(z, w, h)| {
            if w == 0. {
                return vec![V::Z * z];
            }
            [
                (1., 0.),
                (0.45, 1.),
                (0.29, 1.),
                (0., 0.68),
                (-0.29, 1.),
                (-0.45, 1.),
                (-1., 0.),
                (-0.45, -1.),
                (-0.29, -1.),
                (0., -0.68),
                (0.29, -1.),
                (0.45, -1.),
            ]
            .map(|(x, y)| V::new(x * w, y * h, z))
            .to_vec()
        }),
    );
    f.finish(0);
    for p in &mut f.mesh.points {
        *p = V::new(p.x, p.z, -p.y);
    }
    // Downturned octagonal quillons.
    f.mesh.rings(
        [
            (-108., 112., 0.),
            (-105., 114., 10.),
            (-97., 117., 10.),
            (-91., 120., 7.),
            (-38., 132., 8.),
            (-19., 133., 13.),
            (0., 133., 17.),
            (19., 133., 13.),
            (38., 132., 8.),
            (91., 120., 7.),
            (97., 117., 10.),
            (105., 114., 10.),
            (108., 112., 0.),
        ]
        .map(|(x, y, r)| {
            (0..if r == 0. { 1 } else { 8 })
                .map(|i| {
                    let (s, c) = (i as f64 * PI / 4.).sin_cos();
                    V::new(x, y + c * r, s * r * 0.87) * 0.001
                })
                .collect()
        }),
    );
    f.finish(3);
    f.stud(V::new(0., 0.133, 0.013), 0.009);
    f.stud(V::new(0., -0.036, 0.022), 0.006);
    f
}

fn shield() -> Forge {
    let mut f = Forge::default();
    // Bowed kite with a rolled binding and clipped corners.
    let outline = [
        (347., 0.),
        (308., 198.),
        (262., 239.),
        (35., 233.),
        (-177., 176.),
        (-322., 74.),
        (-394., 0.),
        (-322., -74.),
        (-177., -176.),
        (35., -233.),
        (262., -239.),
        (308., -198.),
    ];
    let bow = |y: f64| 0.119 - 0.68 * y * y;
    f.mesh.rings(
        [
            (0., -0.025),
            (0.52, -0.025),
            (0.98, -0.025),
            (1., -0.021),
            (1., 0.),
            (0.985, 0.006),
            (0.905, 0.006),
            (0.894, 0.),
            (0.60, 0.),
            (0.23, 0.),
            (0., 0.),
        ]
        .map(|(r, z)| {
            outline
                .iter()
                .take(if r == 0. { 1 } else { outline.len() })
                .map(|&(x, y)| {
                    let y = y * r * 0.001;
                    V::new(x * r * 0.001, y, bow(y) + z)
                })
                .collect()
        }),
    );
    f.finish(3);
    for (x, y) in outline {
        let y = y * 0.00095;
        f.stud(V::new(x * 0.00095, y, bow(y) + 0.006), 0.009);
    }
    // Raised lozenge, reinforcing spine and transverse ribs.
    for (x, y, z, w) in [
        (0.325, 0.024, 0.119, 0.014),
        (0.055, 0.20, 0.111, 0.025),
        (0.103, 0.075, 0.128, 0.035),
    ] {
        f.mesh.rings(
            [(0., -0.018), (1., -0.018), (1., 0.), (0.84, 0.004), (0., w)].map(|(r, h)| {
                [(x, 0.), (0., y), (-x, 0.), (0., -y)]
                    .iter()
                    .take(if r == 0. { 1 } else { 4 })
                    .map(|&(a, b)| V::new(a * r, b * r, z + h - 0.6 * b * b * r * r))
                    .collect()
            }),
        );
        f.finish(if x > 0.2 { 0 } else { 2 });
    }
    f.stud(V::new(0., 0., 0.16), 0.019);
    // A bent enarme across the padded forearm, riveted to the board.
    for y in [-0.145, -0.054] {
        let r = if y < -0.1 { 0.067 } else { 0.054 };
        f.mesh.rings((0..15).map(|i| {
            let t = PI * (i as f64 - 1.) / 12.;
            let (s, c) = t.sin_cos();
            [(-1., 1.), (1., 1.), (1., -1.), (-1., -1.)]
                .map(|(a, b)| {
                    let d = r + a * 0.0035;
                    V::new(
                        c * d,
                        y + b * 0.018,
                        if i == 0 || i == 14 { 0.094 } else { -s * d },
                    )
                })
                .to_vec()
        }));
    }
    f.finish(1);
    for x in [-0.069, 0.069] {
        f.mesh
            .block(V::new(x, 0.133, 0.025), V::new(0.015, 0.021, 0.129));
    }
    f.finish(3);
    let start = f.mesh.points.len();
    f.mesh.lathe(
        10,
        &[(-0.077, 0.), (-0.071, 0.014), (0.071, 0.014), (0.077, 0.)],
    );
    for p in &mut f.mesh.points[start..] {
        *p = V::new(p.z, 0.133 + p.x, -0.03 + p.y);
    }
    f.finish(1);
    f
}

pub(super) fn items() -> [(Definition, Geometry); 2] {
    let mut blade = sword_contract();
    blade.handle_length_m = 0.13;
    blade.handle_radius_m = 0.0155;
    blade.collision_proxy = Some(CollisionProxy {
        kind: "capsule".into(),
        center_m: [0., 0.507, 0.],
        half_extents_m: [0.023, 0.367, 0.023],
        radius_m: 0.021,
    });
    let mut kite = shield_contract();
    kite.attachment_types = vec!["forearm_strapped".into()];
    kite.fit_restrictions = vec!["Left forearm enarmes with transverse grip".into()];
    kite.modes = std::collections::BTreeMap::from([(
        "forearm_strapped".into(),
        AttachmentFrame {
            joint: "mixamorig:LeftForeArm".into(),
            local_translation: [0., 0.222, 0.],
            local_rotation_xyzw: [0., 1., 0., 0.],
        },
    )]);
    kite.grip_anchor_m = [0., 0.133, -0.03];
    kite.grip_axes = [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]];
    kite.handle_length_m = 0.142;
    kite.handle_radius_m = 0.014;
    kite.collision_proxy = Some(CollisionProxy {
        kind: "box".into(),
        center_m: [-0.024, 0., 0.105],
        half_extents_m: [0.371, 0.239, 0.045],
        radius_m: 0.,
    });
    [
        (
            Definition {
                id: "watch_sword",
                name: "Watch · fullered arming sword",
                slot: "hands",
                socket: "socket_grip.R",
                parent: "hand.R",
                fit: Fit::Socket {
                    proxy: "sword",
                    palm: true,
                },
                tint: "#FFFFFF",
                roughness: 0.39,
                metal: 0.58,
                default_adjustment: Adjustment {
                    offset_m: [-0.058, 0., 0.],
                    rotation_deg: [0., 0., -90.],
                    scale: 1.,
                },
                equipment: Some(blade),
            },
            sword().mesh,
        ),
        (
            Definition {
                id: "watch_shield",
                name: "Watch · ironbound kite",
                slot: "accessory",
                socket: "socket_shield.L",
                parent: "forearm.L",
                fit: Fit::Socket {
                    proxy: "shield",
                    palm: false,
                },
                tint: "#FFFFFF",
                roughness: 0.53,
                metal: 0.44,
                default_adjustment: Adjustment::default(),
                equipment: Some(kite),
            },
            shield().mesh,
        ),
    ]
}

pub(super) fn material(asset: &mut PartAsset) -> Result<()> {
    let f = if asset.part_id == "watch_sword" {
        sword()
    } else {
        shield()
    };
    // Oblique planar projection per shell, including side and end faces.
    for ((uv, p), tile) in asset.mesh.uvs.iter_mut().zip(f.mesh.points).zip(f.tiles) {
        let a = 0.50 + p.x * 0.97 + p.z * 0.17;
        let b = 0.15 + p.y * 0.9 + p.z * 0.16;
        let b = if asset.part_id == "watch_shield" {
            b + 0.35
        } else {
            b
        };
        *uv = [
            (a + (tile % 2) as f64) as f32 * 0.5,
            1. - (b + (tile / 2) as f64) as f32 * 0.5,
        ];
    }
    let name = "forge.jpg";
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(name);
    asset.source_hashes.insert(
        name.into(),
        hex::encode(sha2::Sha256::digest(std::fs::read(&file)?)),
    );
    asset.source = "tools/character-studio/src/attachments/watch.rs".into();
    asset.derivation_script = Some("art/lab/character-studio/tools/cs07_forge.py".into());
    asset
        .material
        .textures
        .insert("diffuse".into(), name.into());
    asset.textures.insert("diffuse".into(), file);
    Ok(())
}
