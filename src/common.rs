pub mod numerics {
    #[derive(Debug, Clone, Copy)]
    pub struct Quantity {
        value: f32,
        max: f32,
        min: f32
    }

    impl Quantity {
        pub fn new(value: f32, max: f32) -> Self {
            Self {
                value,
                max,
                min: 0.0
            }
        }
        pub fn max(&self) -> f32 {
            self.max
        }
        pub fn min(&self) -> f32 {
            self.min
        }
        pub fn value(&self) -> f32 {
            self.value
        }
        pub fn fraction(&self) -> f32 {
            return (self.value/self.max).clamp(0.0, 1.0)
        }
        pub fn is_zero(&self) -> bool {
            self.value <= self.min
        }
        pub fn is_max(&self) -> bool {
            self.value >= self.max
        }
        pub fn decrease(&mut self, amount: f32) {
            if self.value - amount < self.min {
                self.value = self.min
            } else {
                self.value -= amount;
            }
        }
        pub fn increase(&mut self, amount: f32) {
            if self.value + amount > self.max {
                self.value = self.max;
            } else {
                self.value += amount;
            }
        }
    }
}

#[derive(Debug, PartialEq, PartialOrd)]
pub enum FacingDirection {
    UP,
    DOWN,
    LEFT,
    RIGHT
}