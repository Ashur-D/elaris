use super::{joins, letter_space};
use crate::*;

const INTER: &[u8] = include_bytes!("../../../elaris-ui/assets/Inter-Regular.ttf");
const PLEX: &[u8] = include_bytes!("../../../elaris-ui/assets/IBMPlexMono-Regular.ttf");

/// Inter with every glyph's advance `by` font units shorter: a face whose letters run together.
fn closer(by: u16) -> &'static [u8] {
    let mut font = INTER.to_vec();
    let u16_at = |font: &[u8], at: usize| u16::from_be_bytes([font[at], font[at + 1]]);
    let table = |tag: &[u8; 4]| {
        let record = (0..u16_at(&font, 4) as usize).map(|k| 12 + 16 * k).find(|&at| font[at..at + 4] == *tag).unwrap();
        u32::from_be_bytes(font[record + 8..record + 12].try_into().unwrap()) as usize
    };
    let (hhea, hmtx) = (table(b"hhea"), table(b"hmtx"));
    for k in 0..u16_at(&font, hhea + 34) as usize {
        let at = hmtx + 4 * k;
        let advance = u16_at(&font, at).saturating_sub(by);
        font[at..at + 2].copy_from_slice(&advance.to_be_bytes());
    }
    font.leak()
}

#[test]
fn scripts_that_join_their_letters() {
    for c in ['س', 'ܫ', 'ߞ', 'ह', 'ক', 'த', 'ཀ', 'က', 'ខ', 'ᠮ', 'ﷲ'] {
        assert!(joins(c), "{c}");
    }
    for c in ['a', 'é', 'я', 'λ', 'א', 'ก', '中', 'あ', '한', '…', '1'] {
        assert!(!joins(c), "{c}");
    }
}

#[test]
fn letter_space_is_what_a_face_leaves_between_its_letters() {
    let space = |font: &[u8]| letter_space(&FontRef::new(font).unwrap());
    let (inter, plex) = (space(INTER), space(PLEX));
    assert!((inter - 0.100).abs() < 0.002, "Inter {inter}");
    assert!((plex - 0.108).abs() < 0.002, "IBM Plex Mono {plex}");
    let em = 2048.0;
    assert!((space(closer(300)) - (inter - 300.0 / em)).abs() < 1e-4);
}

#[test]
fn letters_touch_in_a_joined_script_a_close_face_or_drawn_small() {
    fn touch(text: &mut TextSystem, words: &str, k: f32, tracking: f32) -> bool {
        let laid = text.layout_rich(words, &[], TextStyle::new(13.0, 400.0), 1.0, None);
        text.letters_touch(&[words], &laid, 0..laid.len(), k, tracking)
    }
    let mut inter = TextSystem::new_local(&[INTER], ("Inter", "Inter"));
    for words in ["Sleeping tab", "Größe", "Вкладка", "", "…"] {
        assert!(!touch(&mut inter, words, 1.0, 0.0), "{words}");
    }
    for words in ["سلام", "हिन्दी", "Mail – بريد"] {
        assert!(touch(&mut inter, words, 1.0, 0.0), "{words}");
    }
    assert!(touch(&mut inter, "Sleeping tab", 0.3, 0.0), "scaled down");
    assert!(touch(&mut inter, "Sleeping tab", 1.0, -1.0), "tracked in");
    assert!(!touch(&mut inter, "Sleeping tab", 0.3, 1.0), "tracked out");

    let mut close = TextSystem::new_local(&[closer(300)], ("Inter", "Inter"));
    assert!(touch(&mut close, "Sleeping tab", 1.0, 0.0), "a face of its own");
    assert!(!touch(&mut close, "Sleeping tab", 1.0, 2.0));
}

#[test]
fn letters_that_smoothing_draws_fatter_touch_sooner() {
    let mut inter = TextSystem::new_local(&[INTER], ("Inter", "Inter"));
    inter.set_respect_user_font_smoothing(false);
    let mut touch = |mode: FontSmoothing, k: f32| {
        inter.set_font_smoothing(mode);
        let words = "Sleeping tab";
        let laid = inter.layout_rich(words, &[], TextStyle::new(13.0, 400.0), 1.0, None);
        inter.letters_touch(&[words], &laid, 0..laid.len(), k, 0.0)
    };
    // 0.65 px between letters of 6.5 px, less 0.1 px at each side of the gap.
    assert!(!touch(FontSmoothing::Off, 0.5));
    assert!(touch(FontSmoothing::On, 0.5));
    assert!(!touch(FontSmoothing::On, 1.0), "at the size of a tab's title");
}
