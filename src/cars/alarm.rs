//! The alarm of a car.
//!
//! The level script can give a car an alarm (`GIVE_CAR_ALARM`, reG2
//! `Source/ScriptThread.cpp:5658`): the alarm rings when the car is stolen
//! or when it takes damage.
//!
//! The alarm of the engine is a state of the car (`Car::TriggerCarAlarm`,
//! reG2 `Source/Car.cpp:2343`): the car starts to flash its lights, and the
//! sound of the alarm rings while the lights flash
//! (`sound_obj::HandleCarAlarmSound_417680`, reG2
//! `Source/sound_obj.cpp:2280`).

/// The ticks of the phase of the flashing lights
/// (`Car::StartLightFlashing_43CAC0`, reG2 `Source/Car.cpp:2356`).
///
/// The engine counts the ticks of the alarm in twelves: every twelfth tick
/// the lights change and the alarm counts one tick down.
const FLASH_PHASE: u8 = 12;

/// The ticks of the alarm (`mFlashCount`, reG2 `Source/Car.cpp:2361`).
///
/// The alarm rings for fifty phases of twelve ticks: twenty seconds at the
/// thirty ticks of the logic of the game.
const FLASH_COUNT: u8 = 50;

/// The alarm of a car.
///
/// The engine keeps the state of the alarm in the car itself: the lights
/// flash (`mBfA4.bLightFlashing`), the alarm counts down
/// (`mFlashCount`) and the phase of the flashing counts down as well
/// (`mFlashPhaseCounter`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarAlarm {
    /// The lights of the car are flashing (`mBfA4.bLightFlashing`).
    pub flashing: bool,
    /// The ticks of the alarm that are left (`mFlashCount`).
    pub flash_count: u8,
    /// The ticks of the phase of the flashing (`mFlashPhaseCounter`).
    pub flash_phase: u8,
    /// The alarm already rang because the car was stolen.  The alarm
    /// only sounds on the first theft of the car: stepping out and
    /// back in again does not set it off a second time.  (Damage and
    /// collisions still trigger the alarm through [`Self::trigger`].)
    pub stolen_rung: bool,
}

impl CarAlarm {
    /// The alarm of a car that does not ring.
    pub const fn new() -> CarAlarm {
        CarAlarm {
            flashing: false,
            flash_count: 0,
            flash_phase: 0,
            stolen_rung: false,
        }
    }

    /// `Car::TriggerCarAlarm_43A9F0` (reG2 `Source/Car.cpp:2343`): the alarm
    /// of the car rings when the car has the alarm, has no driver and is
    /// not destroyed yet.
    ///
    /// The engine does not let the alarm of a car of another player ring
    /// (`mPedType != ped_type::player_2`); the rebuild has no other players.
    ///
    /// * `armed` - the car has the alarm (the flag `car_flag::CarAlarm`,
    ///   which the level script sets).
    /// * `has_driver` - the car has a driver.
    /// * `destroyed` - the car is destroyed (`Car::IsMaxDamage`).
    /// * `emergency_lights` - the emergency lights of the car are on (the
    ///   engine does not flash the lights of an emergency vehicle).
    pub fn trigger(
        &mut self,
        armed: bool,
        has_driver: bool,
        destroyed: bool,
        emergency_lights: bool,
    ) {
        if !armed || has_driver || destroyed {
            // The car has no alarm, or it has a driver, or it is destroyed.
            return;
        }
        if self.flashing {
            // The alarm already rings.
            return;
        }
        if emergency_lights {
            // `Car::StartLightFlashing_43CAC0`: the lights of an emergency
            // vehicle do not flash.
            return;
        }
        self.start_flashing();
    }

    /// [`Self::trigger`] for a stolen car (`Ped::
    /// EnterCarStateMachine_46BDC0`): the alarm only sounds on the first
    /// theft of the car.  Getting out and back in again does not set it
    /// off a second time, even after the alarm has run its course; a
    /// later bullet or collision still can (`Self::trigger`).
    pub fn trigger_when_stolen(
        &mut self,
        armed: bool,
        has_driver: bool,
        destroyed: bool,
        emergency_lights: bool,
    ) {
        if self.stolen_rung {
            return;
        }
        self.trigger(armed, has_driver, destroyed, emergency_lights);
        if self.flashing {
            // The alarm is ringing as the car is stolen (or already was,
            // from a bullet): the theft has sounded it.
            self.stolen_rung = true;
        }
    }

    /// `Car::StartLightFlashing_43CAC0` (reG2 `Source/Car.cpp:2352`): the
    /// lights of the car start to flash and the alarm counts fifty ticks
    /// down.
    fn start_flashing(&mut self) {
        self.flashing = true;
        self.flash_phase = FLASH_PHASE;
        self.flash_count = FLASH_COUNT;
    }

    /// `Car::StopLightFlashing_43CBE0` (reG2 `Source/Car.cpp:3396`): the
    /// lights stop flashing and the alarm stops.
    pub fn stop(&mut self) {
        self.flashing = false;
        self.flash_count = 0;
        self.flash_phase = 0;
    }

    /// `Car::UpdateLights_441E70` (reG2 `Source/Car.cpp:5352`): the alarm
    /// counts down on the logic tick of the game.
    ///
    /// The phase of the flashing counts down every tick, and every twelfth
    /// tick the alarm counts one tick down.  The alarm stops when it is over.
    pub fn update(&mut self) {
        if !self.flashing {
            return;
        }
        // The engine counts the phase down and looks at it afterwards
        // (`mFlashPhaseCounter--; if (mFlashPhaseCounter == 0)`), so the
        // alarm counts one tick down on the twelfth tick.
        self.flash_phase = self.flash_phase.wrapping_sub(1);
        if self.flash_phase != 0 {
            return;
        }
        if self.flash_count > 0 {
            self.flash_count -= 1;
        }
        if self.flash_count == 0 {
            // `Car::StopLightFlashing_43CBE0`: the alarm is over.
            self.stop();
        } else {
            // The next phase of the flashing.
            self.flash_phase = FLASH_PHASE;
        }
    }

    /// Whether the alarm of the car rings.
    ///
    /// The engine plays the sound of the alarm while the lights of the car
    /// flash (`mFlashCount`, reG2 `Source/sound_obj.cpp:2282`).
    pub fn is_ringing(&self) -> bool {
        self.flash_count > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The alarm of a car rings when the car is stolen
    /// (`Car::TriggerCarAlarm_43A9F0`).
    #[test]
    fn the_alarm_of_a_stolen_car_rings() {
        let mut alarm = CarAlarm::new();
        // A car without an alarm stays quiet.
        alarm.trigger(false, false, false, false);
        assert!(!alarm.is_ringing(), "the car has no alarm");
        // A car with an alarm and without a driver rings.
        alarm.trigger(true, false, false, false);
        assert!(alarm.is_ringing(), "the alarm of the stolen car rings");
        assert!(alarm.flashing, "the lights of the car flash");
        assert_eq!(alarm.flash_count, 50, "the alarm counts fifty ticks down");
    }

    /// A car with a driver, a destroyed car and a car of another player do
    /// not ring (`Car::TriggerCarAlarm_43A9F0`).
    #[test]
    fn only_a_car_without_a_driver_rings() {
        let mut alarm = CarAlarm::new();
        // The car has a driver.
        alarm.trigger(true, true, false, false);
        assert!(!alarm.is_ringing(), "the car has a driver");
        // The car is destroyed.
        alarm.trigger(true, false, true, false);
        assert!(!alarm.is_ringing(), "the car is destroyed");
        // The emergency lights are on.
        alarm.trigger(true, false, false, true);
        assert!(!alarm.is_ringing(), "the lights of the car do not flash");
    }

    /// The alarm only sounds on the first theft of the car: when the
    /// player steps out and back in again after the alarm has run its
    /// course, it stays quiet.  A bullet or a collision can still set
    /// it off afterwards.
    #[test]
    fn the_alarm_rings_only_the_first_time_the_car_is_stolen() {
        let mut alarm = CarAlarm::new();
        // The first theft sounds the alarm.
        alarm.trigger_when_stolen(true, false, false, false);
        assert!(alarm.is_ringing(), "the alarm rings on the first theft");
        // It rings for twenty seconds; the theft stays latched.
        for _ in 0..(50 * 12) {
            alarm.update();
        }
        assert!(!alarm.is_ringing(), "the alarm is over");
        // Getting back in does not sound it again.
        alarm.trigger_when_stolen(true, false, false, false);
        assert!(!alarm.is_ringing(), "the second theft stays quiet");
        // But damage still can.
        alarm.trigger(true, false, false, false);
        assert!(alarm.is_ringing(), "a collision still sets the alarm off");
    }

    /// The alarm rings for twenty seconds (`mFlashCount` counts down every
    /// twelfth tick).
    #[test]
    fn the_alarm_rings_for_twenty_seconds() {
        let mut alarm = CarAlarm::new();
        alarm.trigger(true, false, false, false);
        // Twelve ticks: the phase is over, the alarm counts one tick down.
        for _ in 0..12 {
            alarm.update();
        }
        assert_eq!(alarm.flash_count, 49, "the alarm counts one tick down");
        // The alarm rings for fifty phases of twelve ticks.
        for _ in 0..(49 * 12) {
            alarm.update();
        }
        assert_eq!(alarm.flash_count, 0, "the alarm is over");
        assert!(!alarm.is_ringing(), "the alarm does not ring any more");
        assert!(
            !alarm.flashing,
            "the lights of the car do not flash any more"
        );
    }

    /// The alarm of a car that is not stolen does not ring.
    #[test]
    fn the_alarm_of_a_car_that_stands_still_does_not_ring() {
        let mut alarm = CarAlarm::new();
        for _ in 0..1000 {
            alarm.update();
        }
        assert!(!alarm.is_ringing(), "the alarm does not ring");
    }
}
