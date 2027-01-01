//! The life of the player: the health, the armour, the money and the hospital.

use super::*;
use crate::renderer::electric::ELECTROCUTION_THRESHOLD;
use crate::renderer::peds::{
    Corpse, Knockdown, PedDeath, ShoveOutcome, Shoved, ELECTROCUTED_DEATH_TICKS, KNOCKDOWN_FRAMES,
    PLAYER_DEATH_TICKS, PLAYER_LYING_TIME, SHOVE_FRICTION, SHOVE_GRAVITY,
};

impl Player {
    /// The ped's health (0..=100).
    pub fn health(&self) -> u32 {
        self.health
    }

    /// The ped's armour (0..=100).
    pub fn armour(&self) -> u32 {
        self.armour
    }

    /// The player's money.
    pub fn score(&self) -> u32 {
        self.score
    }

    /// Heal the ped; the health never exceeds [`MAX_HEALTH`].
    pub fn add_health(&mut self, amount: u32) {
        self.health = (self.health + amount).min(MAX_HEALTH);
    }

    /// Give the ped armour; it never exceeds [`MAX_HEALTH`].
    pub fn add_armour(&mut self, amount: u32) {
        self.armour = (self.armour + amount).min(MAX_HEALTH);
    }

    /// Damage the ped.
    ///
    /// The armour absorbs the damage first (like in GTA San Andreas), then
    /// the health takes the rest.  `Ped::TakeDamage` in the original only
    /// knows the health.
    ///
    /// The invulnerability power-up makes the player immune: the damage
    /// does nothing at all.  The same is true for the grace period after
    /// the respawn (the notes §28.10).
    ///
    /// `fall` says whether the killing hit came from the front or from
    /// behind (the bullet that killed the ped): the death then plays the
    /// fall of that side before the body lies down
    /// (`Ped::HandlePedHitByObject_45D000`).
    pub fn take_damage(&mut self, damage: u32, fall: Option<bool>) {
        if self.is_invulnerable() {
            return;
        }
        // The arrested ped lies for the countdown like a corpse the
        // ambulance has not reached: the engine's live ped is already
        // at the restart point (the clone left at the scene is the
        // arrested one), so no hit of the world can hurt it further -
        // the arrest is never finished off into a death.
        if self.busted {
            return;
        }
        let absorbed = damage.min(self.armour);
        self.armour -= absorbed;
        self.health = self.health.saturating_sub(damage - absorbed);
        if self.health == 0 {
            self.begin_death(PedDeath::Killed, fall);
        }
    }

    /// Is the player protected from the attacks of the world?
    ///
    /// The player is protected while the invulnerability power-up lasts and
    /// for the short grace period after they come back from the hospital
    /// (`RESPAWN_INVINCIBILITY`).
    pub fn is_invulnerable(&self) -> bool {
        self.respawn_invulnerability > 0.0 || self.powerups.is_active(PowerUp::Invulnerability)
    }

    /// Is the player invisible?
    ///
    /// The invisibility power-up makes the player invisible: the peds of the
    /// world do not notice them (the notes §28.9).  The rebuild has no
    /// hostile peds yet, so only the look of the player changes: the sprite
    /// is drawn grey.
    pub fn is_invisible(&self) -> bool {
        self.powerups.is_active(PowerUp::Invisibility)
    }

    /// The seconds the grace period after the respawn has left.
    pub fn respawn_invulnerability(&self) -> f32 {
        self.respawn_invulnerability
    }

    /// Count the grace period down.
    pub(in crate::renderer) fn tick_respawn_invulnerability(&mut self, seconds: f32) {
        self.respawn_invulnerability = (self.respawn_invulnerability - seconds).max(0.0);
    }

    /// Is the ped dead?
    ///
    /// The ped dies when its health reaches zero (`Ped::TakeDamage_45CE50`).
    /// A dead player is taken to the hospital and comes back to life there.
    pub fn is_dead(&self) -> bool {
        self.health == 0
    }

    /// The damage of a fall.
    ///
    /// The armour does not help against a fall (the notes §28.5): the
    /// damage goes to the health.  The invulnerability power-up does help:
    /// the health of the player does not change at all while it lasts.
    pub(in crate::renderer) fn take_fall_damage(&mut self, damage: u32) {
        if self.powerups.is_active(PowerUp::Invulnerability) {
            return;
        }
        // The landing voices (`Char::UpdateImmobilized`: a hard landing
        // with the event 26, a lethal fall with the scream 27).
        if damage > 0 {
            if damage >= self.health {
                self.set_voice_event(27);
            } else {
                self.set_voice_event(26);
            }
        }
        self.health = self.health.saturating_sub(damage);
        if self.health == 0 {
            self.begin_death(PedDeath::Killed, None);
        }
    }

    /// The ped dies.
    ///
    /// The health goes to zero - the death is like any other death, so the
    /// player is taken to the hospital and comes back to life there.
    ///
    /// A protected player does not die: the invulnerability power-up and
    /// the grace period after the respawn save the player from the
    /// explosion of the car they are in (the notes §28.10).
    pub(in crate::renderer) fn kill(&mut self) {
        if self.is_invulnerable() {
            return;
        }
        self.begin_death(PedDeath::Killed, None);
    }

    /// The ped drowns.
    ///
    /// The water is an instant death: the health goes to zero.  The sea is
    /// not an attack, so it kills even the player that the grace period
    /// after the respawn protects (the notes §28.10).  The invulnerability
    /// power-up is stronger than the grace period: the health of the player
    /// does not change at all while it lasts.
    pub(in crate::renderer) fn drown(&mut self) {
        if self.powerups.is_active(PowerUp::Invulnerability) {
            return;
        }
        // The drowning voice (`Char::DrownPed` event 28).
        self.set_voice_event(28);
        self.begin_death(PedDeath::Killed, None);
    }

    /// Is the ped falling or lying on the ground after a knockdown or a
    /// death (`ped_state_2::lying_on_floor_22`, the death of
    /// `Char::UpdateDead_552E90`)?
    pub(in crate::renderer) fn is_down(&self) -> bool {
        self.down.is_some()
    }

    /// Knock the player down without killing it
    /// (`ped_state_2::lying_on_floor_22`): the player plays the fall, lies
    /// for `lying_left` ticks and gets up again.
    ///
    /// A hit from behind turns the player by 180 degrees first
    /// (`mRotation = mRotation + kAng180_6FD936`).  A player that is
    /// already down or dead keeps the fall (or the corpse) it has.
    pub(in crate::renderer) fn knock_down(&mut self, front: bool, lying_left: u32) {
        if self.is_dead() || self.down.is_some() || self.shoved.is_some() || self.electrocuted > 0 {
            return;
        }
        // The landing voice of the fall (`Char::UpdateImmobilized`
        // event 26; the rebuild sets it at the knockdown, the engine
        // at the landing a few ticks later).
        self.set_voice_event(26);
        if !front {
            self.angle = (self.angle + 180.0).rem_euclid(360.0);
        }
        self.attacking = false;
        self.car_transition = None;
        // A ped on the ground is not in a car (`begin_death` does the same).
        self.set_in_car(false, None);
        self.fall = None;
        self.anim = PlayerAnim::Standing(FrameAnim::new());
        self.down = Some(Knockdown::new(
            front,
            lying_left,
            false,
            Corpse::fall_pose(front, &mut self.rng),
        ));
    }

    /// Is the player arrested by the police on foot?
    ///
    /// The punch of a crew ped that knocks the criminal down busts him
    /// instead of hurting him (`Ped.cpp:9652`: `mBf21C.bBusted = true` for
    /// `react_as_emergency_1` against the player).
    pub fn is_busted(&self) -> bool {
        self.busted
    }

    /// The police arrest the player (`Player::Busted_5679E0`): he is
    /// knocked down and lies for the countdown of 70 ticks
    /// (`mDeathCountdown = 70`, the same 70 as `PLAYER_DEATH_TICKS` in
    /// `Player::Wasted`), then the restart takes him - with the wanted
    /// level cleared by the police service (`ClearWantedPoints`).
    ///
    /// A dead or already arrested ped is not arrested again.  A ped
    /// already down (another cop's punch put him there this tick) is
    /// arrested out of the fall: the arrest takes over the lying time
    /// instead of starting a new fall (`Ped.cpp:9652`: the punch sets
    /// the lying state and `bBusted` together).
    pub(in crate::renderer) fn begin_busted(&mut self, front: bool) {
        if self.is_dead() || self.busted {
            return;
        }
        // The arrest lies longer than the countdown, so the ped does not
        // get up before the restart takes him.
        let lie = PLAYER_DEATH_TICKS + 30;
        if let Some(down) = self.down.as_mut() {
            down.lying_left = down.lying_left.max(lie);
        } else {
            self.knock_down(front, lie);
        }
        self.busted = true;
        self.busted_left = PLAYER_DEATH_TICKS;
    }

    /// A car hit the player and shoved it along
    /// (`Char::HandleCarImpact_5538A0`): the player flies or slides in the
    /// lethal fall and ends as the shove says - it recovers at once, lies
    /// down for the lying time, or dies.
    pub(in crate::renderer) fn shove_by_car(&mut self, shoved: Shoved) {
        self.attacking = false;
        self.car_transition = None;
        // A ped the car shoved is on the ground, never in a car.
        self.set_in_car(false, None);
        self.fall = None;
        self.electrocuted = 0;
        self.shoved = Some(shoved);
    }

    /// Advance the shove of a car by one logic tick: the player flies or
    /// slides in the lethal fall and lands as the shove decided
    /// (`ped_state_2::knocked_recover_24` / `knocked_down_25` /
    /// `knocked_fatal_26`).
    pub(in crate::renderer) fn tick_shove(&mut self, map: &crate::map::GmpMap) {
        let Some(mut shoved) = self.shoved.take() else {
            return;
        };
        shoved.tick();
        self.x += shoved.vx;
        self.y += shoved.vy;
        // The fall speed grows by `kFpPoint01` (0.01) a tick.
        shoved.vz -= SHOVE_GRAVITY;
        self.z += shoved.vz;
        // The highest point of the flight: the fall damage of the landing
        // measures the drop from here.
        shoved.peak_z = shoved.peak_z.max(self.z);
        let ground = map.ground_z(self.x, self.y).unwrap_or(self.z);
        let on_ground = self.z <= ground;
        if on_ground {
            self.z = ground;
            if shoved.vz < 0.0 {
                shoved.vz = 0.0;
            }
        }
        // The pushed object slows down.
        shoved.vx *= SHOVE_FRICTION;
        shoved.vy *= SHOVE_FRICTION;
        let speed = (shoved.vx * shoved.vx + shoved.vy * shoved.vy).sqrt();
        if (on_ground && speed < 0.005) || shoved.age > 300 {
            // The fall hurts (**a rebuild extension**): the engine deals no
            // damage for the shove - the knocked ped simply lies down - but
            // the player the blast throws from a height takes the fall
            // damage of the drop, the same `fall_damage` as a fall off a
            // ledge (the notes §28.5).  The launch of the blast from flat
            // ground rises less than the safe height and hurts nothing; the
            // fatal launch kills on the landing anyway, so its drop is not
            // counted.
            if shoved.outcome != ShoveOutcome::Fatal && !self.is_dead() {
                let damage = fall_damage(shoved.peak_z - self.z);
                if damage > 0 {
                    self.take_fall_damage(damage);
                }
            }
            if self.is_dead() {
                // The fall killed the player: the death takes over
                // (`begin_death` cleared the shove; it must not come back).
                return;
            }
            match shoved.outcome {
                ShoveOutcome::Recover => {
                    self.anim = PlayerAnim::Standing(FrameAnim::new());
                }
                ShoveOutcome::Down => {
                    // It lands and lies on the floor
                    // (`Lying_On_Floor_10`, the pose `Lying_Pose_13`).
                    self.down = Some(Knockdown {
                        front: true,
                        frame: KNOCKDOWN_FRAMES as u8,
                        frame_timer: 0,
                        lying_left: PLAYER_LYING_TIME,
                        fatal: false,
                        pose: Corpse::Lying13,
                    });
                }
                ShoveOutcome::Fatal => {
                    self.begin_death(PedDeath::Killed, None);
                }
            }
        } else {
            self.shoved = Some(shoved);
        }
    }

    /// The player is on fire (`Ped::SetOnFire_45BE70`).
    ///
    /// The flames come from the `fire_197` object the engine attaches to
    /// the ped (`Char::DrawFlamesAndStartScreamTimer_545430`); the
    /// rebuild draws them over the picture of the player.  The water
    /// puts the fire out (`Char::DrownPed`) and the invulnerability
    /// power-up holds it off.
    pub(in crate::renderer) fn set_on_fire(&mut self) {
        if !self.is_invulnerable() {
            self.on_fire = true;
        }
    }

    /// One tick of the burning (`Ped::ManageBurning_45BE90`): one
    /// damage a tick until the water puts it out or the player dies as
    /// the charred corpse.
    pub(in crate::renderer) fn tick_burning(&mut self, in_water: bool) {
        if !self.on_fire || self.busted {
            return;
        }
        if self.is_invulnerable() {
            // The invulnerability power-up puts the fire out.
            self.on_fire = false;
            return;
        }
        if self.car_index().is_some() {
            // A burning player in a car: the engine sets the car on fire
            // (`mCar->HandleCarExplosion`); the rebuild puts out the fire.
            self.on_fire = false;
            return;
        }
        // `Char::DrownPed` puts out the fire of a ped that stands in the
        // water.
        if in_water {
            self.on_fire = false;
        }
        self.health = self.health.saturating_sub(1);
        if self.health == 0 {
            self.begin_death(PedDeath::Burned, None);
        }
    }

    /// One tick of the shock counter (`Ped::ManageShocking_45BC70` for
    /// the player): at the threshold the player is paralyzed in the
    /// jolting animation (`ped_state_2::electrocuted_27`), the counter
    /// drains one a tick either way, and after
    /// [`ELECTROCUTED_DEATH_TICKS`] paralyzed ticks the player dies as
    /// the charred corpse.  Returns true on the tick the paralysis
    /// begins, for the sound of the electrocution.
    ///
    /// The invulnerability power-up - and the grace period after the
    /// respawn - holds the shock off completely, as it did before.
    pub(in crate::renderer) fn tick_electrocution(&mut self) -> bool {
        if self.is_invulnerable() {
            self.shock = 0;
            self.electrocuted = 0;
            return false;
        }
        if self.electrocuted > 0 {
            self.electrocuted += 1;
            if self.shock > 0 {
                self.shock -= 1;
            }
            if self.electrocuted > ELECTROCUTED_DEATH_TICKS {
                self.begin_death(PedDeath::Charred, None);
            }
            return false;
        }
        if self.shock >= ELECTROCUTION_THRESHOLD {
            self.electrocuted = 1;
            if self.shock > 0 {
                self.shock -= 1;
            }
            return true;
        }
        if self.shock > 0 {
            self.shock -= 1;
        }
        false
    }

    /// The death begins: the health goes to zero and the player falls (when
    /// the killing hit came from a side) and lies as its corpse for
    /// [`PLAYER_DEATH_TICKS`] ticks before the hospital takes it
    /// (`Player::Wasted`: `mDeathCountdown = 70`).
    ///
    /// The electrocution leaves the charred corpse
    /// (`PedDeath::Charred`); every other death without a fall leaves one
    /// of the three lying poses at once.
    pub(in crate::renderer) fn begin_death(&mut self, death: PedDeath, fall: Option<bool>) {
        // The electrocution death gets the announcer's "shocking"
        // instead of "wasted" (`char.cpp:6227`).
        self.died_electrocuted = death == PedDeath::Charred;
        self.health = 0;
        self.shoved = None;
        self.electrocuted = 0;
        if self.down.as_ref().is_some_and(|down| down.fatal) {
            return;
        }
        self.death_left = PLAYER_DEATH_TICKS;
        self.attacking = false;
        self.car_transition = None;
        // The dead ped is out of the car it sat in: a corpse in a car would
        // keep travelling with it (`service_trains` puts a riding player at
        // the coach, `drive_player_car` at the player's car).  The engine
        // does the same when a car is destroyed
        // (`Car::KillContainedPeds`, reG2 `Source/Car.cpp:3744`).
        self.set_in_car(false, None);
        self.fall = None;
        self.anim = PlayerAnim::Standing(FrameAnim::new());
        self.down = Some(match (death, fall) {
            (PedDeath::Killed, Some(front)) => {
                if !front {
                    self.angle = (self.angle + 180.0).rem_euclid(360.0);
                }
                Knockdown::new(front, 0, true, Corpse::fall_pose(front, &mut self.rng))
            }
            (death, _) => Knockdown {
                front: true,
                frame: KNOCKDOWN_FRAMES as u8,
                frame_timer: 0,
                lying_left: 0,
                fatal: true,
                pose: Corpse::of_death(death, &mut self.rng),
            },
        });
    }

    /// Bring the dead ped back to life at the given spot.
    ///
    /// The hospital puts the player back on their feet with a full health;
    /// the weapons are taken away, so the player comes back unarmed.  The
    /// armour and the power-ups are gone as well - in the original the
    /// armour is a power-up with a timer, so the accident takes it away
    /// (the notes §28.9).  The money stays: the player did not spend it.
    /// The power-ups that never wear off stay: they are given by a cheat
    /// code (the notes §33.5).
    ///
    /// The hospital gives the player a short grace period: for five
    /// seconds the attacks of the world do nothing (the notes §28.10).
    pub fn revive(&mut self, x: f32, y: f32, z: f32, angle: f32) {
        self.x = x;
        self.y = y;
        self.z = z;
        self.angle = angle;
        self.health = MAX_HEALTH;
        self.armour = 0;
        self.down = None;
        self.shoved = None;
        self.electrocuted = 0;
        self.death_left = 0;
        self.busted = false;
        self.busted_left = 0;
        self.died_electrocuted = false;
        self.weapons.clear();
        self.powerups.clear();
        // The grace period after the respawn: the world is still dangerous
        // for a few seconds (the notes §28.10).
        self.respawn_invulnerability = RESPAWN_INVINCIBILITY;
        self.fall = None;
        self.step = None;
        self.anim = PlayerAnim::Standing(FrameAnim::new());
        self.draw = PlayerDraw::Standing { frame: 0 };
        self.speed = 0.0;
        self.turn_speed = 0.0;
        self.attacking = false;
        self.attack_edge = false;
        self.attack_held = false;
        self.strafe_held = (false, false);
        self.throw_charge = 0;
        // The player comes back on foot - the car is gone with the accident.
        self.set_in_car(false, None);
    }

    /// Add money.
    ///
    /// The money never goes past [`MAX_SCORE`].
    pub fn add_score(&mut self, score: u32) {
        self.score = self.score.saturating_add(score).min(MAX_SCORE);
    }

    /// Set the money.
    ///
    /// The money never goes past [`MAX_SCORE`].
    pub fn set_score(&mut self, score: u32) {
        self.score = score.min(MAX_SCORE);
    }

    /// Spend money; returns false when the player cannot afford it.
    ///
    /// The money never goes negative.
    pub fn spend_score(&mut self, score: u32) -> bool {
        if self.score < score {
            return false;
        }
        self.score -= score;
        true
    }
}
