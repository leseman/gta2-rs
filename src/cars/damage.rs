//! The damage of a car (`Car::AccumulateDamage_43DA90` and the rest).
//!
//! The engine does not have a health of 100 for its cars: it has a **damage
//! value** that grows with every hit and every crash and that is clamped to
//! 32000.  Four things happen while the damage grows
//! (`Car::AccumulateDamage_43DA90`, reG2 `Source/Car.cpp:3689`):
//!
//! * at 16000 the car catches fire - the first flame
//!   (`Car::SpawnDamageFireEffect_43B870`, `Car.cpp:2970`), and the damage
//!   level becomes 3;
//! * at 25000 the car burns bigger - the second flame (`mDamageLevel` 4);
//! * at 31500 the car is prepared for the explosion
//!   (`Car::PrepareForExplosion_43C1C0`, `Car.cpp:3187`): the lights go out;
//! * at 32000 the car explodes (`Car::HandleCarExplosion_43D840`,
//!   `Car.cpp:3596`): the people inside die, the car burns down to a wreck
//!   and its damage becomes 32001 - the value of a car that is destroyed
//!   (`Car::IsMaxDamage`).
//!
//! The damage that arrives is scaled with the **anti strength** of the model
//! (`Car::GetAntiStrength_43A1D0`, `Car.cpp:2026`): the value comes from the
//! `.gci` file of the city (`mAntiStrngth`).  A car with an anti strength of
//! 0.5 takes half the damage of a normal car, a car with 1.25 takes a
//! quarter more.  Most cars of `nyc.gci` have 1.0, the tank (the model 54)
//! has 0.25 and a few models have 1.25.
//!
//! The damage of a crash comes from the impulse of the collision
//! (`Car::ApplyImpactDamage_43D5D0`, `Car.cpp:1918`): the impulse is
//! multiplied by 200 and the result is the damage of the car.

/// The biggest damage a car can take (`mDamage` is clamped to 32000).
pub const MAX_DAMAGE: u32 = 32000;

/// The damage of a car that is destroyed (`mDamage == 32001`).
///
/// `Car::IsMaxDamage` asks for this value; the car cannot be entered any
/// more and it does not burn a second time.
pub const DESTROYED_DAMAGE: u32 = 32001;

/// The damage at which the car catches fire (`mDamageLevel` 3).
pub const FIRE_DAMAGE: u32 = 16000;

/// The damage at which the car burns bigger (`mDamageLevel` 4).
pub const BIG_FIRE_DAMAGE: u32 = 25000;

/// The damage at which the car is prepared for the explosion.
pub const EXPLOSION_DAMAGE: u32 = 31500;

/// The ticks between the explosion of a car and the wreck
/// (`Car::StartWreckCountdown_441380`, `Car.cpp:4794`).
pub const WRECK_COUNTDOWN: u32 = 50;

/// The flags of a car (`car_flags.hpp`, reG2 `Source/car_flags.hpp`).
///
/// The level script sets them (`ScriptThread.cpp:5679`), so a car of the
/// script can be bulletproof or rocketproof.
pub mod car_flag {
    /// `car_flag::TrailerDetached` (0x1): the trailer of the car was
    /// detached, so the car does not take it again until it is farther away
    /// (`Car::TryHitchTrailer_442810`).
    pub const TRAILER_DETACHED: u16 = 0x1;
    /// `car_flag::NoCollisionDamage` (0x8): a crash does no damage.
    pub const NO_COLLISION_DAMAGE: u16 = 0x8;
    /// `car_flag::CarAlarm` (0x80): the car has an alarm.
    ///
    /// The level script gives a car the alarm (`GIVE_CAR_ALARM`, reG2
    /// `Source/ScriptThread.cpp:5658`): the alarm rings when the car is
    /// stolen or when it takes damage (`Car::TriggerCarAlarm_43A9F0`).
    pub const CAR_ALARM: u16 = 0x80;
    /// `car_flag::Bulletproof` (0x100): the bullets do no damage.
    pub const BULLETPROOF: u16 = 0x100;
    /// `car_flag::Rocketproof` (0x200): the rockets do no damage.
    pub const ROCKETPROOF: u16 = 0x200;
    /// `car_flag::Flameproof` (0x400): the flames do no damage.
    pub const FLAMEPROOF: u16 = 0x400;
}

/// The bits of the damaged areas (`CarDeltaBitsEnum`, reG2
/// `Source/enums.hpp:3`).
///
/// The bits 0 to 4 are the five places of a car that can be damaged; the
/// bits 22 to 31 are their mirror images on the other side of the car.  The
/// bits are the keys of the **delta sprites** of the style file: the picture
/// of a damaged car is the picture of the car with the deltas of the
/// damaged areas drawn over it (`DamageAreaFlags::ApplyDamageDeltas`,
/// reG2 `Source/sprite.cpp:355`).
pub mod area_bit {
    /// `TopLeftDamage_0`.
    pub const TOP_LEFT: u32 = 1 << 0;
    /// `TopRightDamage_1`.
    pub const TOP_RIGHT: u32 = 1 << 1;
    /// `BottomRightDamage_2`.
    pub const BOTTOM_RIGHT: u32 = 1 << 2;
    /// `BottomLeftDamage_3`.
    pub const BOTTOM_LEFT: u32 = 1 << 3;
    /// `WindshieldDamage_4`.
    pub const WINDSHIELD: u32 = 1 << 4;
    /// `BackRightBrakeLight_5`.
    pub const BACK_RIGHT_BRAKE_LIGHT: u32 = 1 << 5;
    /// `FrontRightHeadlight_6`.
    pub const FRONT_RIGHT_HEADLIGHT: u32 = 1 << 6;
    /// `BottomRightDoor1_7`: the first frame of the door 0.
    pub const BOTTOM_RIGHT_DOOR1: u32 = 1 << 7;
    /// `BottomRightDoor2_8`: the second frame of the door 0.
    pub const BOTTOM_RIGHT_DOOR2: u32 = 1 << 8;
    /// `BottomRightDoor3_9`: the third frame of the door 0.
    pub const BOTTOM_RIGHT_DOOR3: u32 = 1 << 9;
    /// `BottomRightDoor4_10`: the fourth frame of the door 0.
    pub const BOTTOM_RIGHT_DOOR4: u32 = 1 << 10;
    /// `TopRightDoor1_11`.
    pub const TOP_RIGHT_DOOR1: u32 = 1 << 11;
    /// `TopRightDoor2_12`.
    pub const TOP_RIGHT_DOOR2: u32 = 1 << 12;
    /// `TopRightDoor3_13`.
    pub const TOP_RIGHT_DOOR3: u32 = 1 << 13;
    /// `TopRightDoor4_14`.
    pub const TOP_RIGHT_DOOR4: u32 = 1 << 14;
    /// `BottomLeftRoofLight_15`.
    pub const BOTTOM_LEFT_ROOF_LIGHT: u32 = 1 << 15;
    /// `BottomRightRoofLight_16`.
    pub const BOTTOM_RIGHT_ROOF_LIGHT: u32 = 1 << 16;
    /// `TopLeftRoofLight_17`.
    pub const TOP_LEFT_ROOF_LIGHT: u32 = 1 << 17;
    /// `TopRightRoofLight_18`.
    pub const TOP_RIGHT_ROOF_LIGHT: u32 = 1 << 18;
    /// `BackLeftBrakeLight_22`: the mirror image of the brake light 5.
    pub const BACK_LEFT_BRAKE_LIGHT: u32 = 1 << 22;
    /// `FrontLeftHeadlight_23`: the mirror image of the headlight 6.
    pub const FRONT_LEFT_HEADLIGHT: u32 = 1 << 23;
    /// `BottomLeftDoor1_24`: the mirror image of the door 7.
    pub const BOTTOM_LEFT_DOOR1: u32 = 1 << 24;
    /// `BottomLeftDoor2_25`: the mirror image of the door 8.
    pub const BOTTOM_LEFT_DOOR2: u32 = 1 << 25;
    /// `BottomLeftDoor3_26`: the mirror image of the door 9.
    pub const BOTTOM_LEFT_DOOR3: u32 = 1 << 26;
    /// `BottomLeftDoor4_27`: the mirror image of the door 10.
    pub const BOTTOM_LEFT_DOOR4: u32 = 1 << 27;
    /// `TopLeftDoor1_28`: the mirror image of the door 11.
    pub const TOP_LEFT_DOOR1: u32 = 1 << 28;
    /// `TopLeftDoor2_29`: the mirror image of the door 12.
    pub const TOP_LEFT_DOOR2: u32 = 1 << 29;
    /// `TopLeftDoor3_30`: the mirror image of the door 13.
    pub const TOP_LEFT_DOOR3: u32 = 1 << 30;
    /// `TopLeftDoor4_31`: the mirror image of the door 14.
    pub const TOP_LEFT_DOOR4: u32 = 1 << 31;
}

/// The place of a car that takes the damage.
///
/// The engine calls it the "damage area" (`Car::DamageArea_43CF30`,
/// `Car.cpp:3442`); the script calls it `miss2_0x11C`.  The number of the
/// area is the one of the engine: 0 is the bottom right, 1 the bottom left,
/// 2 the top right, 3 the top left and 4 the windscreen.
///
/// The names of the corners are the ones of the **picture** of the car and
/// not the ones of the car itself: the picture of a car in the style file
/// is a view from above with the front of the car at the **bottom** of the
/// picture and the right side of the car on the left, so the "top left"
/// corner of the picture is the rear right corner of the car.  The deltas
/// of the style file follow the picture, and the engine names the areas
/// after them - the name "FrontRightHeadlight_6" of a delta is the name of
/// the **picture**, so the headlight of the picture's right side is the
/// headlight of the car's left side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageArea {
    /// The bottom right corner of the picture.
    BottomRight,
    /// The bottom left corner of the picture.
    BottomLeft,
    /// The top right corner of the picture.
    TopRight,
    /// The top left corner of the picture.
    TopLeft,
    /// The windscreen of the car.
    Windscreen,
}

impl DamageArea {
    /// The number of the area in the engine.
    pub fn index(self) -> u8 {
        match self {
            DamageArea::BottomRight => 0,
            DamageArea::BottomLeft => 1,
            DamageArea::TopRight => 2,
            DamageArea::TopLeft => 3,
            DamageArea::Windscreen => 4,
        }
    }

    /// The area of the engine's number.
    pub fn from_index(index: u8) -> Option<DamageArea> {
        match index {
            0 => Some(DamageArea::BottomRight),
            1 => Some(DamageArea::BottomLeft),
            2 => Some(DamageArea::TopRight),
            3 => Some(DamageArea::TopLeft),
            4 => Some(DamageArea::Windscreen),
            _ => None,
        }
    }

    /// The area of the corner of the collision shape of the car.
    ///
    /// `Car::TryDamageArea_43D2C0` (reG2 `Source/Car.cpp:3520`) takes the
    /// number of the corner of the collision shape of the car and sends it
    /// to `Car::DamageArea_43CF30`: the corner 0 is the top left corner of
    /// the picture, the corner 1 the top right one, the corner 2 the bottom
    /// right one and the corner 3 the bottom left one.
    ///
    /// The corner 0 is the place (-w/2, -h/2) of the shape
    /// (`SpriteShape::UpdateRotatedBoundingBox_5A3550`), that is the rear
    /// right corner of the car.
    pub fn from_collision_area(area: u8) -> Option<DamageArea> {
        match area {
            0 => Some(DamageArea::TopLeft),
            1 => Some(DamageArea::TopRight),
            2 => Some(DamageArea::BottomRight),
            3 => Some(DamageArea::BottomLeft),
            _ => None,
        }
    }

    /// The area of the car that a hit at the given place hits.
    ///
    /// The place is the direction of the hit in the frame of the car: the
    /// local +x is the left side of the car and the local +y is its front.
    /// The frame is the one of the engine:
    ///
    /// * the angle of the car is 0 when it drives to the south and 90 when
    ///   it drives to the east (`Ang16::PolarToCartesian_41FC20`), and the
    ///   engine turns the car to the left by growing the angle, so the local
    ///   +x - the side of the doors 0 and 2, which the engine asks for the
    ///   pavement at the angle `mRotation + 90`
    ///   (`Car::IsStoppedWithPavementAtDoor_43B140`) - is the **left** side
    ///   of the car;
    /// * the local +y is the front: the wheels of the front have a positive
    ///   y (`CarPhysics::UpdateWheelSkidEffects`) and the front window a
    ///   positive one (`Car::SpawnDamageFireEffect_43B870`).
    ///
    /// The answer is the corner of the **picture** of the car that the hit
    /// touched: the picture has the front of the car at the bottom and the
    /// right side of the car on the left, and the corner of the collision
    /// shape of the car is the corner of the picture
    /// (`SpriteShape::UpdateRotatedBoundingBox_5A3550` gives the corner 0
    /// the place (-w/2, -h/2) and `Car::TryDamageArea_43D2C0` sends the
    /// corner 0 to the area "TopLeft" - the top left corner of the
    /// picture).  A crash on the front left side of the car is therefore
    /// the "BottomRight" area of the engine.
    pub fn of_local_hit(local_x: f32, local_y: f32) -> DamageArea {
        match (local_y >= 0.0, local_x >= 0.0) {
            // The front left corner of the car: the bottom right corner
            // of the picture.
            (true, true) => DamageArea::BottomRight,
            // The front right corner of the car: the bottom left corner
            // of the picture.
            (true, false) => DamageArea::BottomLeft,
            // The rear right corner of the car: the top left corner of the
            // picture.
            (false, false) => DamageArea::TopLeft,
            // The rear left corner of the car: the top right corner of the
            // picture.
            (false, true) => DamageArea::TopRight,
        }
    }
}

/// The damage of a car (`Car::mDamage`, `Car::mDamageLevel`,
/// `Car::mDamagedAreas` and `Car::mWreckCountdown`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CarDamage {
    /// `mDamage`: the damage of the car, 0..=32000.
    ///
    /// The value 32001 means that the car is destroyed
    /// (`Car::IsMaxDamage`).
    pub damage: u32,
    /// `mDamageLevel`: the stage of the fire of the car.
    ///
    /// 0 = the car does not burn, 3 = the car catches fire (the damage of
    /// 16000), 4 = the car burns bigger (the damage of 25000).
    pub level: u8,
    /// `mDamagedAreas`: the bits of the places of the car that are damaged.
    pub areas: u32,
    /// `mWreckCountdown`: the ticks until the car turns into a wreck.
    pub wreck_countdown: u32,
}

impl CarDamage {
    /// A car that is not damaged.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Car::IsMaxDamage`: the car is destroyed and cannot be entered.
    pub fn is_destroyed(&self) -> bool {
        self.damage >= DESTROYED_DAMAGE
    }

    /// Does the car burn? (`mDamageLevel` 3 or 4.)
    pub fn is_burning(&self) -> bool {
        self.level >= 3
    }

    /// `Car::AccumulateDamage_43DA90` (reG2 `Source/Car.cpp:3689`).
    ///
    /// The damage is scaled with the anti strength of the model, the sum is
    /// clamped to 32000 and the stage of the fire follows the damage.  The
    /// damage that was really applied is returned: the engine uses it for
    /// the score of the player (`PlayerScoreTracker::
    /// AwardCarDamageScore`).
    pub fn accumulate(&mut self, damage: i32, anti_strength: f32) -> i32 {
        if self.is_destroyed() {
            return 0;
        }
        // `Fix16 scaled_damage = (anti_strength * Fix16(damage))`: the
        // product of two `Fix16` numbers has its fractional bits cut off,
        // so the result is the integer part of the product.
        let mut applied = (anti_strength * damage as f32).floor() as i32;
        if applied == 0 && anti_strength != 0.0 {
            // A car with an anti strength of its own takes at least one
            // point of damage.
            applied = 1;
        }
        // `this->mDamage += applied_damage; if (mDamage < 0 || mDamage >
        // 32000) mDamage = 32000;`
        let sum = self.damage as i64 + applied as i64;
        self.damage = if sum < 0 || sum > MAX_DAMAGE as i64 {
            MAX_DAMAGE
        } else {
            sum as u32
        };
        // The fire of the car.
        if self.damage >= FIRE_DAMAGE {
            if self.level < 3 {
                // `Car::SpawnDamageFireEffect(1, pVec)`.
                self.level = 3;
            }
            if self.damage >= BIG_FIRE_DAMAGE && self.level < 4 {
                // `Car::SpawnDamageFireEffect(2, pVec)`.
                self.level = 4;
            }
        }
        applied
    }

    /// `Car::ApplyImpactDamage_43D5D0` (reG2 `Source/Car.cpp:1918`).
    ///
    /// The damage of a crash: the impulse of the collision times 200.
    pub fn apply_impact(&mut self, impulse: f32, anti_strength: f32) -> i32 {
        // `AccumulateDamage((damage * 200).ToInt(), &kZeroPoint)`: the
        // product is a `Fix16`, so only its integer part is used.
        let damage = (impulse * 200.0).floor() as i32;
        self.accumulate(damage, anti_strength)
    }

    /// `Car::GetDamageFactorOnSpeed_439EE0` (reG2 `Source/Car.cpp:1957`).
    ///
    /// A damaged car is slower: at the damage of 16000 the car has lost half
    /// of its speed and at 32000 it cannot move at all.
    pub fn speed_factor(&self) -> f32 {
        if self.damage >= FIRE_DAMAGE {
            (DESTROYED_DAMAGE as f32 - self.damage as f32) / FIRE_DAMAGE as f32
        } else {
            1.0
        }
    }

    /// `Car::TryDamageArea_43D2C0` (reG2 `Source/Car.cpp:3520`) and
    /// `Car::DamageArea_43CF30` (`Car.cpp:3442`).
    ///
    /// The place of the car that was hit is marked, so that the picture of
    /// the car shows the damage.  The engine only marks the place when the
    /// damage is big enough: the anti strength of the model times the
    /// damage of the hit has to be at least 1.
    pub fn try_damage_area(
        &mut self,
        area: DamageArea,
        amount: f32,
        anti_strength: f32,
        popup_headlights: bool,
        top_roof_lights: bool,
    ) -> bool {
        if self.is_destroyed() {
            return false;
        }
        if anti_strength * amount < 1.0 {
            return false;
        }
        self.mark_damage_area(area, popup_headlights, top_roof_lights);
        true
    }

    /// `Car::DamageArea_43CF30`: mark the place as damaged, without the
    /// threshold of `TryDamageArea`.
    ///
    /// The crush of a car by a tank or a heavy car
    /// (`Car::ProcessCarToCarImpact` crush_damage) damages every place of
    /// the crushed car this way.
    pub fn damage_area(&mut self, area: DamageArea, popup_headlights: bool, top_roof_lights: bool) {
        self.mark_damage_area(area, popup_headlights, top_roof_lights);
    }

    /// Mark the place as damaged (the bits of a crash into the place).
    fn mark_damage_area(
        &mut self,
        area: DamageArea,
        popup_headlights: bool,
        top_roof_lights: bool,
    ) {
        match area {
            DamageArea::BottomRight => {
                self.areas &= !area_bit::FRONT_RIGHT_HEADLIGHT;
                if popup_headlights {
                    self.areas &= !area_bit::TOP_RIGHT_DOOR1;
                    self.areas &= !area_bit::TOP_RIGHT_DOOR2;
                    self.areas &= !area_bit::TOP_RIGHT_DOOR3;
                    self.areas &= !area_bit::TOP_RIGHT_DOOR4;
                }
                self.areas |= area_bit::BOTTOM_RIGHT;
            }
            DamageArea::BottomLeft => {
                self.areas |= area_bit::BOTTOM_LEFT;
                self.areas &= !area_bit::FRONT_LEFT_HEADLIGHT;
                if popup_headlights {
                    self.areas &= !area_bit::TOP_LEFT_DOOR1;
                    self.areas &= !area_bit::TOP_LEFT_DOOR2;
                    self.areas &= !area_bit::TOP_LEFT_DOOR3;
                    self.areas &= !area_bit::TOP_LEFT_DOOR4;
                }
            }
            DamageArea::TopRight => {
                // `Car::ResetTopRightRoofLight_43C310` (reG2
                // `Source/Car.cpp:3217`): the roof light of the top right
                // corner goes out when the car has top roof lights and
                // the corner is not damaged yet.
                if top_roof_lights && self.areas & area_bit::TOP_RIGHT == 0 {
                    self.areas &= !area_bit::TOP_RIGHT_ROOF_LIGHT;
                }
                self.areas |= area_bit::TOP_RIGHT;
                self.areas &= !area_bit::BACK_RIGHT_BRAKE_LIGHT;
            }
            DamageArea::TopLeft => {
                // `Car::ResetTopLeftRoofLight_43C470` (reG2
                // `Source/Car.cpp:3242`).
                if top_roof_lights && self.areas & area_bit::TOP_LEFT == 0 {
                    self.areas &= !area_bit::TOP_LEFT_ROOF_LIGHT;
                }
                self.areas |= area_bit::TOP_LEFT;
                self.areas &= !area_bit::BACK_LEFT_BRAKE_LIGHT;
            }
            DamageArea::Windscreen => {
                self.areas |= area_bit::WINDSHIELD;
            }
        }
    }

    /// `Car::RepairDamage_43D400` (reG2 `Source/Car.cpp:3545`).
    ///
    /// The car is whole again: the damage, the stage of the fire and the
    /// damaged places are gone.
    pub fn repair(&mut self) {
        self.damage = 0;
        self.level = 0;
        self.areas = 0;
        self.wreck_countdown = 0;
    }
}

/// The damage a weapon does to a car.
///
/// `Car::HandleCarHitByObject_43F130` (reG2 `Source/Car.cpp:4091`): the
/// rocket and the molotov destroy the car, the flame does a little damage,
/// the pistol does more than the machine gun and every other bullet does
/// the same as the machine gun.  The double damage power-up doubles the
/// damage (`GetDamageMultiplier_45CF90`, `Car.cpp:4072`).
pub fn weapon_damage(model: u16, flags: u16, multiplier: i32) -> i32 {
    let damage = match model {
        // `objects::rocket_bullet_128` and `objects::moving_molotov_138`.
        crate::weapons::bullet::ROCKET | crate::weapons::bullet::MOVING_MOLOTOV => {
            if flags & car_flag::ROCKETPROOF != 0 {
                0
            } else {
                32000
            }
        }
        // `objects::fire_hitting_194`: the flame of the flamethrower.
        194 => {
            if flags & car_flag::FLAMEPROOF != 0 {
                0
            } else {
                100
            }
        }
        // `objects::pistol_bullet_265`.
        crate::weapons::bullet::PISTOL => {
            if flags & car_flag::BULLETPROOF != 0 {
                0
            } else {
                1600
            }
        }
        // Every other bullet: the machine gun, the shotgun, the invisible
        // bullets and the flame thrower's bullet.
        _ => {
            if flags & car_flag::BULLETPROOF != 0 {
                0
            } else {
                800
            }
        }
    };
    damage * multiplier
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_damage_grows_and_is_clamped() {
        let mut damage = CarDamage::new();
        assert_eq!(damage.accumulate(800, 1.0), 800);
        assert_eq!(damage.damage, 800);
        // The sum is clamped to 32000.
        damage.accumulate(32000, 1.0);
        assert_eq!(damage.damage, MAX_DAMAGE);
    }

    #[test]
    fn the_anti_strength_scales_the_damage() {
        let mut damage = CarDamage::new();
        // The tank (the model 54) has an anti strength of 0.25.
        assert_eq!(damage.accumulate(32000, 0.25), 8000);
        assert_eq!(damage.damage, 8000);
        // A car with an anti strength of 1.25 takes a quarter more.
        let mut damage = CarDamage::new();
        assert_eq!(damage.accumulate(800, 1.25), 1000);
    }

    #[test]
    fn a_car_with_an_anti_strength_takes_at_least_one_point() {
        let mut damage = CarDamage::new();
        assert_eq!(damage.accumulate(1, 0.5), 1);
        // A car without an anti strength (0) takes nothing at all.
        let mut damage = CarDamage::new();
        assert_eq!(damage.accumulate(800, 0.0), 0);
        assert_eq!(damage.damage, 0);
    }

    #[test]
    fn the_car_catches_fire_and_burns_bigger() {
        let mut damage = CarDamage::new();
        assert_eq!(damage.level, 0);
        damage.accumulate(FIRE_DAMAGE as i32 - 1, 1.0);
        assert_eq!(damage.level, 0, "the car does not burn yet");
        damage.accumulate(1, 1.0);
        assert_eq!(damage.level, 3, "the car catches fire");
        damage.accumulate((BIG_FIRE_DAMAGE - FIRE_DAMAGE) as i32, 1.0);
        assert_eq!(damage.level, 4, "the car burns bigger");
    }

    #[test]
    fn a_destroyed_car_takes_no_more_damage() {
        let mut damage = CarDamage::new();
        damage.accumulate(32000, 1.0);
        assert_eq!(damage.damage, MAX_DAMAGE);
        // The explosion sets the damage to 32001.
        damage.damage = DESTROYED_DAMAGE;
        assert!(damage.is_destroyed());
        assert_eq!(damage.accumulate(800, 1.0), 0);
    }

    #[test]
    fn a_damaged_car_is_slower() {
        let mut damage = CarDamage::new();
        assert_eq!(damage.speed_factor(), 1.0);
        damage.accumulate(FIRE_DAMAGE as i32, 1.0);
        assert!((damage.speed_factor() - 1.0).abs() < 0.001);
        damage.accumulate(8000, 1.0);
        assert!((damage.speed_factor() - 0.5).abs() < 0.001);
    }

    #[test]
    fn the_weapons_do_the_damage_of_the_engine() {
        // The machine gun does 800, the pistol 1600.
        assert_eq!(
            weapon_damage(crate::weapons::bullet::MACHINE_GUN, 0, 1),
            800
        );
        assert_eq!(weapon_damage(crate::weapons::bullet::PISTOL, 0, 1), 1600);
        // The rocket destroys the car.
        assert_eq!(weapon_damage(crate::weapons::bullet::ROCKET, 0, 1), 32000);
        // The flame does 100.
        assert_eq!(weapon_damage(194, 0, 1), 100);
        // The double damage power-up doubles the damage.
        assert_eq!(
            weapon_damage(crate::weapons::bullet::MACHINE_GUN, 0, 2),
            1600
        );
        // A bulletproof car takes nothing.
        assert_eq!(
            weapon_damage(
                crate::weapons::bullet::MACHINE_GUN,
                car_flag::BULLETPROOF,
                1
            ),
            0
        );
        // A rocketproof car is not destroyed by the rocket.
        assert_eq!(
            weapon_damage(crate::weapons::bullet::ROCKET, car_flag::ROCKETPROOF, 1),
            0
        );
    }

    #[test]
    fn a_car_takes_forty_machine_gun_bullets() {
        let mut damage = CarDamage::new();
        for _ in 0..39 {
            damage.accumulate(
                weapon_damage(crate::weapons::bullet::MACHINE_GUN, 0, 1),
                1.0,
            );
        }
        assert_eq!(damage.damage, 31200);
        assert!(damage.is_burning(), "the car burns before it explodes");
        damage.accumulate(
            weapon_damage(crate::weapons::bullet::MACHINE_GUN, 0, 1),
            1.0,
        );
        assert_eq!(damage.damage, MAX_DAMAGE);
    }

    #[test]
    fn the_damaged_places_of_the_car_are_marked() {
        let mut damage = CarDamage::new();
        assert!(damage.try_damage_area(DamageArea::TopLeft, 800.0, 1.0, false, false));
        assert!(damage.areas & area_bit::TOP_LEFT != 0);
        assert!(damage.areas & area_bit::BACK_LEFT_BRAKE_LIGHT == 0);
        // A small hit does not mark the place.
        let mut damage = CarDamage::new();
        assert!(!damage.try_damage_area(DamageArea::TopLeft, 0.5, 1.0, false, false));
        assert_eq!(damage.areas, 0);
    }

    /// The corner of the picture that a hit touches.
    ///
    /// The picture of a car in the style file is a view from above with the
    /// front of the car at the bottom of the picture and the right side of
    /// the car on the left, so the corners of the picture are the corners
    /// of the car upside down.
    #[test]
    fn the_area_of_a_hit_is_the_corner_of_the_picture() {
        // The hit is on the front left side of the car: the local x is
        // positive (the left side of the car) and the local y is positive
        // (its front).  The corner of the picture is the bottom right one.
        assert_eq!(DamageArea::of_local_hit(1.0, 1.0), DamageArea::BottomRight);
        // The front right corner of the car.
        assert_eq!(DamageArea::of_local_hit(-1.0, 1.0), DamageArea::BottomLeft);
        // The rear right corner of the car.
        assert_eq!(DamageArea::of_local_hit(-1.0, -1.0), DamageArea::TopLeft);
        // The rear left corner of the car.
        assert_eq!(DamageArea::of_local_hit(1.0, -1.0), DamageArea::TopRight);
    }

    /// The chain of the engine: the corner of the collision shape, the area
    /// of the engine and the bit of the delta.
    ///
    /// `Car::TryDamageArea_43D2C0` (reG2 `Source/Car.cpp:3520`) sends the
    /// corner 0 to the area 3, the corner 1 to the area 2, the corner 2 to
    /// the area 0 and the corner 3 to the area 1; `Car::DamageArea_43CF30`
    /// (`Source/Car.cpp:3442`) sets the bit of the picture: the area 0 sets
    /// the bit 2, the area 1 the bit 3, the area 2 the bit 1 and the area 3
    /// the bit 0.
    ///
    /// The corners of the collision shape are the corners of the picture:
    /// the corner 0 is the place (-w/2, -h/2), the rear right corner of the
    /// car.
    #[test]
    fn the_corner_of_the_car_is_the_corner_of_the_picture() {
        // The corner 0 of the collision shape: the rear right of the car.
        assert_eq!(
            DamageArea::from_collision_area(0),
            Some(DamageArea::TopLeft)
        );
        assert_eq!(
            DamageArea::from_collision_area(1),
            Some(DamageArea::TopRight)
        );
        assert_eq!(
            DamageArea::from_collision_area(2),
            Some(DamageArea::BottomRight)
        );
        assert_eq!(
            DamageArea::from_collision_area(3),
            Some(DamageArea::BottomLeft)
        );
        // The number of the script is the number of the area.
        assert_eq!(DamageArea::BottomRight.index(), 0);
        assert_eq!(DamageArea::BottomLeft.index(), 1);
        assert_eq!(DamageArea::TopRight.index(), 2);
        assert_eq!(DamageArea::TopLeft.index(), 3);
        assert_eq!(DamageArea::Windscreen.index(), 4);
    }

    /// `Car::ResetTopLeftRoofLight_43C470` (reG2 `Source/Car.cpp:3242`):
    /// the roof light of the top left corner goes out when the corner is
    /// damaged - but only when the car has top roof lights.
    #[test]
    fn the_roof_light_goes_out_when_the_corner_is_damaged() {
        // A car with top roof lights.
        let mut damage = CarDamage::new();
        damage.areas |= area_bit::TOP_LEFT_ROOF_LIGHT;
        assert!(damage.try_damage_area(DamageArea::TopLeft, 800.0, 1.0, false, true));
        assert!(
            damage.areas & area_bit::TOP_LEFT_ROOF_LIGHT == 0,
            "the roof light goes out"
        );

        // A car without top roof lights keeps the bit.
        let mut damage = CarDamage::new();
        damage.areas |= area_bit::TOP_LEFT_ROOF_LIGHT;
        assert!(damage.try_damage_area(DamageArea::TopLeft, 800.0, 1.0, false, false));
        assert!(
            damage.areas & area_bit::TOP_LEFT_ROOF_LIGHT != 0,
            "the car has no roof light to switch off"
        );
    }
}
