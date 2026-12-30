/// Color tokens used by both canvas callbacks and generated CSS.
#[derive(Clone, Copy)]
pub struct Palette<C> {
    pub ground: C,
    pub panel: C,
    pub raised: C,
    pub ink: C,
    pub muted: C,
    pub edge: C,
    pub accent: C,
    pub positive: C,
    pub negative: C,
    pub secondary: C,
}
