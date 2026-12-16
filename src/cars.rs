//! The car model data: `CARI`, `ModelPhysics` and the `.gci` file.
//!
//! The original game has two sources for a car model: the style file's
//! `CARI` chunk (the sprite, the footprint, the flags, the remaps, the
//! doors, ...) and the city's `.gci` file (`nyc.gci`, the handling of the
//! car).  `ModelPhysics` is the handling record of one model; the `.gci`
//! file is a tokenized `binmake` stream, not packed binary records.
//!
//! The engine reads it with `CarInfoTable::LoadModelPhysics_4546D0` into
//! `ModelPhysics` records and keys them by `mModel`.  This module reads the
//! shipped `nyc.gci` format: comments in `{...}`, whitespace separators,
//! byte fields (`model`, `turbo`, `value`, `pad`) and `Fix16` fields
//! marked with `f`, in the order of the original `ModelPhysics` struct.

pub mod alarm;
pub mod car_sounds;
pub mod damage;
pub mod door_alignment;
pub mod doors;
pub mod engine;
pub mod horn;
pub mod models;
pub mod physics;
pub mod player;
pub mod skid;
pub mod slope;
pub mod trailer;

pub use damage::{CarDamage, DamageArea};
pub use doors::{door_offset, door_world_position};
pub use physics::{CarInfo, CarPhysics};
pub use player::{car_physics, CarInput};

/// The handling of one car model (`.gci` `ModelPhysics`, `nyc.gci`).
///
/// `Fix16` fields are read as plain values in tiles-per-tick units; no
/// unit conversion happens here.  `max_speed` is the top speed of the car,
/// `thrust` its acceleration force, the `gear*` fields the gears.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelPhysics {
    /// `mModel`: the car model id.
    pub model: u8,
    /// `mTurbo`: the model has a turbo.
    pub turbo: bool,
    /// `mValue`: scoring value, not physics.
    pub value: u8,
    /// `mMass`: the mass of the car.
    pub mass: f32,
    /// `mFrontDriveBias`: fraction of the drive on the front wheels.
    pub front_drive_bias: f32,
    /// `mFrontMassBias`: fraction of the mass on the front.
    pub front_mass_bias: f32,
    /// `mBrakeFriction`: brake force scale.
    pub brake_friction: f32,
    /// `mTurnIn`: steering/grip shaping.
    pub turn_in: f32,
    /// `mTurnRatio`: steering angle/ratio.
    pub turn_ratio: f32,
    /// `mRearEndStability`: rear-force multiplier.
    pub rear_end_stability: f32,
    /// `mHandbrakeSlideValue`: handbrake rear-grip scaling.
    pub handbrake_slide_value: f32,
    /// `mThrust`: base engine thrust.
    pub thrust: f32,
    /// `mMaxSpeed`: top speed.
    pub max_speed: f32,
    /// `mAntiStrngth`: damage resistance.
    pub anti_strength: f32,
    /// `mSkedThreshold`: base skid threshold.
    pub sked_threshold: f32,
    /// `mGear1Multiplier`: gear 1 torque multiplier.
    pub gear1_multiplier: f32,
    /// `mGear2Multiplier`: gear 2 torque multiplier.
    pub gear2_multiplier: f32,
    /// `mGear3Multiplier`: gear 3 torque multiplier.
    pub gear3_multiplier: f32,
    /// `mGear2Speed`: speed threshold for gear 2.
    pub gear2_speed: f32,
    /// `mGear3Speed`: speed threshold for gear 3.
    pub gear3_speed: f32,
}

/// The `ModelPhysics` records of a `.gci` file, keyed by model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CarInfoTable {
    physics: Vec<ModelPhysics>,
}

impl CarInfoTable {
    /// Build a table from the records of a `.gci` file.
    pub fn new(physics: Vec<ModelPhysics>) -> Self {
        Self { physics }
    }

    /// The `ModelPhysics` of a car model.
    pub fn physics_of(&self, model: u8) -> Option<&ModelPhysics> {
        self.physics.iter().find(|p| p.model == model)
    }

    /// The top speed of a car model (`mMaxSpeed`).
    pub fn max_speed(&self, model: u8) -> Option<f32> {
        self.physics_of(model).map(|p| p.max_speed)
    }

    /// The number of records.
    pub fn len(&self) -> usize {
        self.physics.len()
    }

    /// No car model has handling.
    pub fn is_empty(&self) -> bool {
        self.physics.is_empty()
    }

    /// The records in file order.
    pub fn records(&self) -> &[ModelPhysics] {
        &self.physics
    }

    /// The records in file order, to change.
    pub fn records_mut(&mut self) -> &mut [ModelPhysics] {
        &mut self.physics
    }
}

/// The number of tokens of one `ModelPhysics` record.
const TOKENS_PER_MODEL: usize = 21;

/// Parse a `.gci` file into `ModelPhysics` records.
///
/// The token stream has, per model, 4 byte fields + 17 `Fix16` fields:
/// `model`, `turbo`, `value`, `pad`, `mass`, `front_drive_bias`,
/// `front_mass_bias`, `brake_friction`, `turn_in`, `turn_ratio`,
/// `rear_end_stability`, `handbrake_slide_value`, `thrust`, `max_speed`,
/// `anti_strength`, `skid_threshold`, `gear1_multiplier`,
/// `gear2_multiplier`, `gear3_multiplier`, `gear2_speed`, `gear3_speed`.
pub fn parse_gci(data: &[u8]) -> Result<Vec<ModelPhysics>, String> {
    let text = String::from_utf8_lossy(data);
    let tokens = tokenize_gci(&text)?;
    let mut physics = Vec::new();
    let mut pos = 0usize;
    while pos < tokens.len() {
        if pos + TOKENS_PER_MODEL > tokens.len() {
            return Err(format!(
                "a model record needs {TOKENS_PER_MODEL} tokens, only {} left",
                tokens.len() - pos
            ));
        }
        let field = |n: usize| tokens[pos + n].as_str();
        let model = parse_byte(field(0)).map_err(|e| format!("model: {e}"))?;
        let turbo = parse_byte(field(1)).map_err(|e| format!("turbo: {e}"))? != 0;
        let value = parse_byte(field(2)).map_err(|e| format!("value: {e}"))?;
        let _pad = parse_byte(field(3)).map_err(|e| format!("pad: {e}"))?;
        let mut floats = [0.0f32; 17];
        for (i, slot) in floats.iter_mut().enumerate() {
            let name = match i {
                0 => "mass",
                1 => "front_drive_bias",
                2 => "front_mass_bias",
                3 => "brake_friction",
                4 => "turn_in",
                5 => "turn_ratio",
                6 => "rear_end_stability",
                7 => "handbrake_slide_value",
                8 => "thrust",
                9 => "max_speed",
                10 => "anti_strength",
                11 => "skid_threshold",
                12 => "gear1_multiplier",
                13 => "gear2_multiplier",
                14 => "gear3_multiplier",
                15 => "gear2_speed",
                _ => "gear3_speed",
            };
            *slot = parse_fix16(field(4 + i)).map_err(|e| format!("{name}: {e}"))?;
        }
        physics.push(ModelPhysics {
            model,
            turbo,
            value,
            mass: floats[0],
            front_drive_bias: floats[1],
            front_mass_bias: floats[2],
            brake_friction: floats[3],
            turn_in: floats[4],
            turn_ratio: floats[5],
            rear_end_stability: floats[6],
            handbrake_slide_value: floats[7],
            thrust: floats[8],
            max_speed: floats[9],
            anti_strength: floats[10],
            sked_threshold: floats[11],
            gear1_multiplier: floats[12],
            gear2_multiplier: floats[13],
            gear3_multiplier: floats[14],
            gear2_speed: floats[15],
            gear3_speed: floats[16],
        });
        pos += TOKENS_PER_MODEL;
    }
    Ok(physics)
}

/// `ConvertAllMass`: `mMass = mMass * (kOneTenth + kOne)`.
pub fn convert_mass(physics: &mut [ModelPhysics]) {
    for p in physics {
        p.mass *= 1.0 + 0x666 as f32 / 16384.0;
    }
}

/// Split a `.gci` stream into tokens, dropping `{...}` comments.
fn tokenize_gci(text: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_comment = false;
    for ch in text.chars() {
        if in_comment {
            if ch == '}' {
                in_comment = false;
            }
            continue;
        }
        match ch {
            '{' => {
                flush_token(&mut current, &mut tokens);
                in_comment = true;
            }
            '(' | ')' | ' ' | '\t' | '\n' | '\r' => flush_token(&mut current, &mut tokens),
            _ => current.push(ch),
        }
    }
    flush_token(&mut current, &mut tokens);
    if in_comment {
        return Err("EOF in comment".to_string());
    }
    Ok(tokens)
}

fn flush_token(current: &mut String, tokens: &mut Vec<String>) {
    if !current.is_empty() {
        tokens.push(std::mem::take(current));
    }
}

fn parse_byte(token: &str) -> Result<u8, String> {
    let token = token.strip_prefix('b').unwrap_or(token);
    token
        .parse::<u8>()
        .map_err(|_| format!("invalid byte `{token}`"))
}

/// A `Fix16` value; `f` marks a float in the `.gci` stream.  Leading `-`
/// negates, plain integers are accepted as values too.
fn parse_fix16(token: &str) -> Result<f32, String> {
    let (negated, rest) = match token.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, token),
    };
    let rest = rest.strip_prefix('f').unwrap_or(rest);
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    let value = rest
        .parse::<f32>()
        .map_err(|_| format!("invalid number `{token}`"))?;
    Ok(if negated { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal one-model `.gci` record, in the shipped layout.
    fn sample() -> String {
        let mut s = String::new();
        s.push_str("{a comment}\n"); // comments are skipped
        s.push_str("{Car name}\n");
        s.push_str("3 {model}\n0 {turbo}\n50 {value}\n0 {pad}\n");
        // 17 Fix16 fields, in order.
        let fields = [
            "f16.500 {mass}",
            "f1.000 {front drive bias}",
            "f0.500 {front mass bias}",
            "f1.750 {brake friction}",
            "f0.145 {turn in}",
            "f0.450 {turn ratio}",
            "f1.250 {rear end stability}",
            "f0.180 {handbrake slide value}",
            "f0.152 {thrust}",
            "f0.245 {max_speed}",
            "f1.000 {anti strength}",
            "f0.065 {skid threshhold}",
            "f0.550 {gear1 multiplier}",
            "f0.680 {gear2 multiplier}",
            "f1.000 {gear3 multiplier}",
            "f0.107 {gear2 speed}",
            "f0.165 {gear3 speed}",
        ];
        s.push_str(&fields.join("\n"));
        s
    }

    #[test]
    fn gci_records_are_read() {
        let physics = parse_gci(sample().as_bytes()).expect("the sample parses");
        assert_eq!(physics.len(), 1);
        let p = &physics[0];
        assert_eq!(p.model, 3);
        assert!(!p.turbo);
        assert_eq!(p.value, 50);
        assert!((p.mass - 16.5).abs() < 1e-6);
        assert!((p.max_speed - 0.245).abs() < 1e-6);
        assert!((p.thrust - 0.152).abs() < 1e-6);
        assert!((p.gear1_multiplier - 0.55).abs() < 1e-6);
        assert!((p.gear2_multiplier - 0.68).abs() < 1e-6);
        assert!((p.gear3_multiplier - 1.0).abs() < 1e-6);
        assert!((p.gear2_speed - 0.107).abs() < 1e-6);
        assert!((p.gear3_speed - 0.165).abs() < 1e-6);
        let table = CarInfoTable::new(physics);
        assert!((table.max_speed(3).expect("model 3") - 0.245).abs() < 1e-6);
        assert_eq!(table.max_speed(4), None);
    }

    #[test]
    fn convert_mass_scales_by_1_1() {
        let mut physics = vec![ModelPhysics {
            mass: 16.5,
            ..Default::default()
        }];
        convert_mass(&mut physics);
        assert!((physics[0].mass - 18.1496).abs() < 1e-4);
    }
}
