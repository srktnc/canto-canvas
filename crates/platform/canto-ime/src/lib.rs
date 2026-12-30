use unicode_segmentation::UnicodeSegmentation;
#[derive(Default)]
pub struct Preedit {
    pub text: String,
    pub cursor: Option<(usize, usize)>,
}
impl Preedit {
    pub fn update(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        text.clone_into(&mut self.text);
        let snap = |index| {
            text.grapheme_indices(true)
                .map(|(offset, _)| offset)
                .find(|&offset| offset >= index)
                .unwrap_or(text.len())
        };
        self.cursor = cursor.map(|(a, b)| (snap(a), snap(b)));
    }
}

#[test]
fn preedit_snaps_inside_a_cluster() {
    let mut state = Preedit::default();
    state.update("e\u{301}x", Some((1, 2)));
    assert_eq!(state.cursor, Some((3, 3)));
}
