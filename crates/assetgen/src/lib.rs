#![recursion_limit = "512"]
//! Deterministic parametric asset construction kernel and versioned recipe engine.
//!
//! Generic geometry operations (`surface`, `mesh`, `validate`, `export`) are
//! separate from anatomical fit operations (`measurements`), the versioned
//! component/recipe schema (`recipe`) and execution (`generator`). Apparel and
//! armour templates are data recipes under `templates/`, not hardcoded finished
//! models. Coordinates in recipes/measurements are millimetres, `+Y` up, `+Z`
//! front, `+X` anatomical left; GLB/OBJ exports convert to metres.
pub mod body_surface;
pub mod clearance;
pub mod deform;
pub mod diagnostics;
pub mod export;
pub mod generator;
pub mod las66_hierarchy;
pub mod math;
pub mod measurements;
pub mod mesh;
pub mod prop_geometry;
pub mod prop_schema;
pub mod prop_textures;
pub mod recipe;
pub mod report;
pub mod rigging;
pub mod rigid_armor;
pub mod schema;
pub mod surface;
pub mod tailoring;
pub mod textures;
pub mod validate;
