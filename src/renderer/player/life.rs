//! The life of the player: the health, the armour, the money and the hospital.

use super::*;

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
    pub fn take_damage(&mut self, damage: u32) {
        if self.is_invulnerable() {
            return;
        }
        let absorbed = damage.min(self.armour);
        self.armour -= absorbed;
        self.health = self.health.saturating_sub(damage - absorbed);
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
        self.health = self.health.saturating_sub(damage);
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
        self.health = 0;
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
        self.health = 0;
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
