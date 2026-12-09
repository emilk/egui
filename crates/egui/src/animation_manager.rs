use crate::{
    Id, IdMap, InputState,
    emath::{NumExt as _, remap_clamp},
};

#[derive(Clone, Default)]
pub(crate) struct AnimationManager {
    bools: IdMap<BoolAnim>,
    values: IdMap<ValueAnim>,
}

#[derive(Clone, Debug)]
struct BoolAnim {
    last_value: f32,
    last_tick: f64,
}

#[derive(Clone, Debug)]
struct ValueAnim {
    from_value: f32,

    to_value: f32,

    /// when did `value` last toggle?
    toggle_time: f64,
}

impl AnimationManager {
    /// See [`crate::Context::animate_bool`] for documentation
    pub fn animate_bool(
        &mut self,
        input: &InputState,
        animation_time: f32,
        id: Id,
        value: bool,
    ) -> f32 {
        let (start, end) = if value { (0.0, 1.0) } else { (1.0, 0.0) };
        match self.bools.get_mut(&id) {
            None => {
                self.bools.insert(
                    id,
                    BoolAnim {
                        last_value: end,
                        last_tick: input.time - input.stable_dt as f64,
                    },
                );
                end
            }
            Some(anim) => {
                let BoolAnim {
                    last_value,
                    last_tick,
                } = anim;
                let current_time = input.time;
                let elapsed = ((current_time - *last_tick) as f32).at_most(input.stable_dt);
                let new_value = *last_value + (end - start) * elapsed / animation_time;
                *last_value = if new_value.is_finite() {
                    new_value.clamp(0.0, 1.0)
                } else {
                    end
                };
                *last_tick = current_time;
                *last_value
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

                // On the frame we toggle we don't want to return the old value,
                // so we extrapolate forwards by half a frame, towards the current target:
                let time_since_toggle =
                    (input.time - anim.toggle_time) as f32 + input.predicted_dt * 0.5;
                remap_clamp(
                    time_since_toggle,
                    0.0..=animation_time,
                    anim.from_value..=anim.to_value,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AnimationManager;
    use crate::{Id, InputState};

    #[test]
    fn zero_duration_value_animation_reaches_target_immediately() {
        let mut animations = AnimationManager::default();
        let input = InputState::default();
        let id = Id::unique("value_animation");

        assert_eq!(animations.animate_value(&input, 0.0, id, 0.0), 0.0);
        assert_eq!(animations.animate_value(&input, 0.0, id, 1.0), 1.0);
        assert_eq!(animations.animate_value(&input, 0.0, id, 2.0), 2.0);
    }

    /// Reversing a value animation mid-way must turn around from where the
    /// animation actually is. The half-frame look-ahead must be applied to the
    /// new target, not to the old trajectory.
    #[test]
    fn reversing_value_animation_turns_around_immediately() {
        let mut animations = AnimationManager::default();
        let mut input = InputState::default();
        input.predicted_dt = 0.1;
        let id = Id::unique("value_animation_reversal");
        let animation_time = 1.0;

        input.time = 0.0;
        assert_eq!(
            animations.animate_value(&input, animation_time, id, 0.0),
            0.0
        );

        // Start animating towards 1.0 at t=0.1:
        input.time = 0.1;
        animations.animate_value(&input, animation_time, id, 1.0);

        // One frame later the value is 0.15: 0.1 seconds of animation,
        // plus the half-frame look-ahead.
        input.time = 0.2;
        let before = animations.animate_value(&input, animation_time, id, 1.0);
        assert!((before - 0.15).abs() < 1e-6, "{before}");

        // Reverse the target. At this point the animation has actually reached
        // 0.2, so the returned value must not be extrapolated further along the
        // old trajectory (which would give 0.25) before turning around.
        input.time = 0.3;
        let true_position = (input.time - 0.1) as f32 / animation_time;
        let reversed = animations.animate_value(&input, animation_time, id, 0.0);
        assert!(
            reversed <= true_position + 1e-6,
            "reversal extrapolated along the old trajectory: {before} -> {reversed} \
             (position {true_position})"
        );

        // It now keeps moving towards the new target:
        let mut last = reversed;
        for frame in 4..=20 {
            input.time = frame as f64 * 0.1;
            let value = animations.animate_value(&input, animation_time, id, 0.0);
            assert!(value <= last + 1e-6, "went back up: {last} -> {value}");
            last = value;
        }
        assert_eq!(last, 0.0);
    }
}
