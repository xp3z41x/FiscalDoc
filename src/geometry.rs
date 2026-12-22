#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

pub const A4: Size = Size { width: 210.0, height: 297.0 };

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn moved(&self, x: f32, y: f32) -> Self {
        Self::new(self.x + x, self.y + y, self.width, self.height)
    }

    pub fn between(&self, other: &Self, share: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * share;
        Self::new(
            mix(self.x, other.x),
            mix(self.y, other.y),
            mix(self.width, other.width),
            mix(self.height, other.height),
        )
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn inset(&self, horizontal: f32, vertical: f32) -> Self {
        Self::new(
            self.x + horizontal,
            self.y + vertical,
            (self.width - 2.0 * horizontal).max(0.0),
            (self.height - 2.0 * vertical).max(0.0),
        )
    }

    pub fn middle(&self, width: f32, height: f32) -> Self {
        let x = (self.x + (self.width - width) / 2.0).round();
        let y = (self.y + (self.height - height) / 2.0).round();
        Self::new(x, y, width, height)
    }

    pub fn take_top(&mut self, height: f32) -> Self {
        let height = height.min(self.height);
        let top = Self::new(self.x, self.y, self.width, height);
        self.y += height;
        self.height -= height;
        top
    }

    pub fn columns(&self, weights: &[f32]) -> Vec<Self> {
        let total: f32 = weights.iter().sum();
        let mut x = self.x;
        weights
            .iter()
            .map(|weight| {
                let width = self.width * weight / total;
                let column = Self::new(x, self.y, width, self.height);
                x += width;
                column
            })
            .collect()
    }
}
