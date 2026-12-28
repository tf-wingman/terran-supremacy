//! One pulse for the outcome of an order. Stick repeats and wheel navigation
//! never queue feedback, and a dropped pulse cannot reach a later controller.
use bevy::{
    input::gamepad::{GamepadRumbleIntensity, GamepadRumbleRequest},
    prelude::{Entity, MessageWriter},
};
use std::time::Duration;

pub enum Pulse {
    Deploy,
    Connect,
    Move,
    Blocked,
}

#[derive(Default)]
pub struct Haptics {
    pending: Option<Pulse>,
    ready_at: f64,
}

impl Haptics {
    pub fn queue(&mut self, pulse: Pulse) {
        self.pending = Some(pulse);
    }

    pub fn flush(
        &mut self,
        device: Option<Entity>,
        enabled: bool,
        now: f64,
        out: &mut MessageWriter<GamepadRumbleRequest>,
    ) {
        let (Some(pulse), Some(gamepad)) = (self.pending.take(), device) else {
            return;
        };
        if !enabled || cfg!(target_arch = "wasm32") || now < self.ready_at {
            return;
        }
        // Gilrs schedules in 50 ms ticks. Leave a tick of air between
        // requests because Bevy adds the strengths of concurrent effects.
        let (strength, millis) = match pulse {
            Pulse::Deploy => (0.28, 100),
            Pulse::Connect => (0.24, 50),
            Pulse::Move => (0.16, 50),
            Pulse::Blocked => (0.19, 150),
        };
        let duration = Duration::from_millis(millis);
        self.ready_at = now + duration.as_secs_f64() + 0.05;
        out.write(GamepadRumbleRequest::Add {
            gamepad,
            intensity: GamepadRumbleIntensity::strong_motor(strength),
            duration,
        });
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use bevy::ecs::{message::Messages, system::SystemState, world::World};

    #[test]
    fn only_the_confirming_pad_receives_a_single_bounded_pulse() {
        let mut world = World::new();
        world.init_resource::<Messages<GamepadRumbleRequest>>();
        let a = Some(world.spawn_empty().id());
        let b = Some(world.spawn_empty().id());
        let mut writer = SystemState::<MessageWriter<GamepadRumbleRequest>>::new(&mut world);
        let mut feedback = Haptics::default();
        {
            let mut out = writer.get_mut(&mut world);
            feedback.queue(Pulse::Deploy);
            feedback.flush(a, false, 0., &mut out);
            feedback.flush(b, true, 1., &mut out);
            feedback.queue(Pulse::Move);
            feedback.flush(None, true, 2., &mut out);
            feedback.flush(b, true, 3., &mut out);
            feedback.queue(Pulse::Connect);
            feedback.flush(a, true, 4., &mut out);
            feedback.queue(Pulse::Connect);
            feedback.flush(a, true, 4.01, &mut out);
            feedback.flush(b, true, 5., &mut out);
            feedback.queue(Pulse::Blocked);
            feedback.flush(b, true, 6., &mut out);
        }
        let mut messages = world.resource_mut::<Messages<GamepadRumbleRequest>>();
        let mut requests = messages.drain();
        for (target, millis) in [(a, 50), (b, 150)] {
            let Some(GamepadRumbleRequest::Add {
                gamepad,
                intensity,
                duration,
            }) = requests.next()
            else {
                panic!("missing order feedback");
            };
            assert_eq!(Some(gamepad), target);
            assert_eq!(duration, Duration::from_millis(millis));
            assert!((0.1..0.3).contains(&intensity.strong_motor));
            assert_eq!(intensity.weak_motor, 0.);
        }
        assert!(requests.next().is_none());
    }
}
