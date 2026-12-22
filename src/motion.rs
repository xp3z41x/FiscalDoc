#[derive(Clone, Copy, Debug, Default)]
pub struct Spring {
    pub at: f32,
    speed: f32,
}

impl Spring {
    pub fn resting(at: f32) -> Self {
        Self { at, speed: 0.0 }
    }

    pub fn follow(&mut self, goal: f32, stiffness: f32, precision: f32, seconds: f32) -> bool {
        let decay = (-stiffness * seconds).exp();
        let distance = self.at - goal;
        let pull = (self.speed + stiffness * distance) * seconds;
        self.speed = (self.speed - stiffness * pull) * decay;
        self.at = goal + (distance + pull) * decay;
        let settled = (self.at - goal).abs() < precision && self.speed.abs() < precision * stiffness;
        if settled {
            *self = Self::resting(goal);
        }
        !settled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrives_softly_without_overshoot_at_any_frame_rate() {
        for rate in [30.0, 60.0, 144.0, 240.0] {
            let mut spring = Spring::default();
            let mut previous = 0.0;
            let mut frames = 0;
            while spring.follow(1000.0, 20.0, 0.5, 1.0 / rate) {
                assert!(spring.at >= previous && spring.at <= 1000.0, "{rate}: {}", spring.at);
                previous = spring.at;
                frames += 1;
            }
            assert_eq!(spring.at, 1000.0);
            assert!((0.3..0.8).contains(&(frames as f32 / rate)), "{rate}: {frames}");
        }
    }

    #[test]
    fn keeps_its_speed_when_the_goal_moves() {
        let mut spring = Spring::default();
        for _ in 0..6 {
            spring.follow(300.0, 20.0, 0.5, 1.0 / 60.0);
        }
        let before = spring.at;
        spring.follow(600.0, 20.0, 0.5, 1.0 / 60.0);
        assert!(spring.at - before > 10.0);
    }
}
