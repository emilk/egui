use crate::{
    Id, IdMap, InputState,
    emath::{lerp, remap_clamp},
};

#[derive(Clone, Default)]
pub(crate) struct AnimationManager {
    bools: IdMap<BoolAnim>,
    values: IdMap<ValueAnim>,
}

#[derive(Clone, Debug)]
struct BoolAnim {
    /// The value the current animation started from.
    from_value: f32,

    /// The value we are animating towards: `0.0` or `1.0`.
    to_value: f32,

    /// When the current animation towards [`Self::to_value`] started.
    start_time: f64,
}

impl BoolAnim {
    /// The current value, and whether the animation is still in progress.
    fn value_at(&self, now: f64, animation_time: f32, easing: fn(f32) -> f32) -> (f32, bool) {
        if animation_time <= 0.0 {
            return (self.to_value, false);
        }
        let t = (((now - self.start_time) as f32) / animation_time).clamp(0.0, 1.0);
        (lerp(self.from_value..=self.to_value, easing(t)), t < 1.0)
    }
}

#[derive(Clone, Debug)]
struct ValueAnim {
    from_value: f32,

    to_value: f32,

    /// when did `value` last toggle?
    toggle_time: f64,
}

impl AnimationManager {
    /// See [`crate::Context::animate_bool`] for documentation.
    ///
    /// Returns the current value, and whether the animation is still in progress.
    pub fn animate_bool(
        &mut self,
        input: &InputState,
        animation_time: f32,
        id: Id,
        value: bool,
        easing: fn(f32) -> f32,
    ) -> (f32, bool) {
        let target = if value { 1.0 } else { 0.0 };
        match self.bools.get_mut(&id) {
            None => {
                self.bools.insert(
                    id,
                    BoolAnim {
                        from_value: target,
                        to_value: target,
                        start_time: input.time,
                    },
                );
                (target, false)
            }
            Some(anim) => {
                if anim.to_value != target {
                    // Reverse the animation from where it is right now,
                    // so the value doesn't jump when the target changes mid-animation:
                    let current = anim.value_at(input.time, animation_time, easing).0;
                    anim.from_value = current;
                    anim.to_value = target;
                    anim.start_time = input.time;
                }
                anim.value_at(input.time, animation_time, easing)
            }
        }
    }

    pub fn animate_value(
        &mut self,
        input: &InputState,
        animation_time: f32,
        id: Id,
        value: f32,
    ) -> f32 {
        match self.values.get_mut(&id) {
            None => {
                self.values.insert(
                    id,
                    ValueAnim {
                        from_value: value,
                        to_value: value,
                        toggle_time: -f64::INFINITY, // long time ago
                    },
                );
                value
            }
            Some(anim) => {
                if animation_time == 0.0 {
                    anim.from_value = value;
                    anim.to_value = value;
                    anim.toggle_time = input.time;
                    return value;
                }

                let time_since_toggle = (input.time - anim.toggle_time) as f32;
                // On the frame we toggle we don't want to return the old value,
                // so we extrapolate forwards by half a frame:
                let time_since_toggle = time_since_toggle + input.predicted_dt * 0.5;
                let current_value = remap_clamp(
                    time_since_toggle,
                    0.0..=animation_time,
                    anim.from_value..=anim.to_value,
                );
                if anim.to_value != value {
                    anim.from_value = current_value; // start new animation from current position of playing animation
                    anim.to_value = value;
                    anim.toggle_time = input.time;
                }
                current_value
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AnimationManager;
    use crate::{Id, InputState, emath::easing};

    #[test]
    fn zero_duration_value_animation_reaches_target_immediately() {
        let mut animations = AnimationManager::default();
        let input = InputState::default();
        let id = Id::unique("value_animation");

        assert_eq!(animations.animate_value(&input, 0.0, id, 0.0), 0.0);
        assert_eq!(animations.animate_value(&input, 0.0, id, 1.0), 1.0);
        assert_eq!(animations.animate_value(&input, 0.0, id, 2.0), 2.0);
    }

    #[test]
    fn zero_duration_bool_animation_reaches_target_immediately() {
        let mut animations = AnimationManager::default();
        let input = InputState::default();
        let id = Id::unique("bool_animation");

        assert_eq!(
            animations
                .animate_bool(&input, 0.0, id, true, easing::cubic_out)
                .0,
            1.0
        );
        assert_eq!(
            animations
                .animate_bool(&input, 0.0, id, false, easing::cubic_out)
                .0,
            0.0
        );
        assert_eq!(
            animations
                .animate_bool(&input, 0.0, id, true, easing::cubic_out)
                .0,
            1.0
        );
    }

    /// Reversing an eased bool animation mid-way used to jump, because the
    /// easing function was mirrored when the target flipped.
    #[test]
    fn reversing_eased_bool_animation_does_not_jump() {
        use crate::{Context, RawInput};

        let ctx = Context::default();
        let id = Id::unique("bool_animation");
        let animation_time = 0.2;
        let frame_time = 1.0 / 60.0;

        let step = |frame: usize, value: bool| {
            let mut result: f32 = 0.0;
            let output = ctx.run_ui(
                RawInput {
                    time: Some(frame as f64 * frame_time),
                    ..Default::default()
                },
                |ui| {
                    result = ui.ctx().animate_bool_with_time_and_easing(
                        id,
                        value,
                        animation_time,
                        easing::cubic_out,
                    );
                },
            );
            output.drop_without_applying_deltas();
            result
        };

        // Start open:
        assert_eq!(step(0, true), 1.0);

        // Animate half-way towards closed:
        let mut last: f32 = 0.0;
        for frame in 1..7 {
            last = step(frame, false);
        }
        assert!(0.0 < last && last < 0.5, "{last}");

        // Reverse: the value must keep moving at the normal frame step,
        // instead of jumping to the mirrored easing curve.
        let reversed = step(7, true);
        assert!(
            (reversed - last).abs() < 0.15,
            "jumped from {last} to {reversed}"
        );

        // It keeps moving smoothly towards one:
        let mut last = reversed;
        for frame in 8..28 {
            let value = step(frame, true);
            assert!(last <= value + 1e-6, "went back down: {last} -> {value}");
            assert!((value - last).abs() < 0.35, "jump: {last} -> {value}");
            last = value;
        }
        assert_eq!(last, 1.0);
    }
}
