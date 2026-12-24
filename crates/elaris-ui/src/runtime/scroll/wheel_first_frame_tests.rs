use super::*;

const DT_60: f64 = 1.0 / 60.0;

#[test]
fn bezier_wheel_ease_advances_on_first_positive_frame_and_ignores_zero_or_catch_up() {
    let mut ease = WheelEase::new(0.0, 120.0, 1.0, WheelCurve::Chromium);
    assert!(ease.fresh);

    // A step of nothing and pre-notch catch-up steps keep a fresh ease at rest.
    ease.advance(0.0, false);
    assert!(ease.fresh, "a step of nothing must keep fresh");
    assert_eq!(ease.value(), 0.0, "a step of nothing must keep offset at 0");
    ease.advance(0.05, true);
    assert!(ease.fresh, "catch-up before first real frame must keep fresh");
    assert_eq!(ease.value(), 0.0, "catch-up before first real frame must keep offset at 0");

    // First six 60 Hz frames match cubic-bezier(0.42, 0, 0.58, 1) over 200 ms starting at frame 1.
    let mut first_six = Vec::with_capacity(6);
    let mut prev = 0.0;
    for frame in 1..=6 {
        ease.advance(DT_60, false);
        assert!(!ease.fresh, "frame {frame} must clear fresh");
        let v = ease.value();
        assert!(v > prev && v < 120.0, "frame {frame} must advance strictly: {prev} -> {v}");
        prev = v;
        first_six.push(v.round() as i64);
    }
    assert_eq!(first_six, [2, 7, 15, 28, 43, 60]);
}
