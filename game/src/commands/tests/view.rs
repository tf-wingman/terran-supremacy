use super::*;

#[test]
fn settings_can_be_queried_or_adjusted_independently_without_graph_edits() {
    let mut b = pair();
    let before = (b.data.clone(), b.selection.clone(), b.serial);
    for args in [
        json!({}),
        json!({"music":0}),
        json!({"effects":100}),
        json!({"effects_delta":-100}),
        json!({"music_delta":100}),
        json!({"mute":false}),
        json!({"track":"Orbital Dawn"}),
        json!({"track":"Voyage","music":80,"effects_delta":5,"mute":true}),
        json!({"zoom":8}),
        json!({"zoom":400}),
        json!({"zoom_delta":-100}),
        json!({"sky":"black_hole"}),
        json!({"motion":false,"labels":true,"snap":false,"grid":true}),
    ] {
        assert!(matches!(
            apply(&mut b, &[], "adjust_view", args),
            Ok(Effect::AdjustView(_))
        ));
    }
    assert_eq!((b.data, b.selection, b.serial), before);
}

#[test]
fn reject_unbounded_conflicting_or_unadvertised_controls() {
    let mut b = pair();
    for args in [
        json!({"music":-1}),
        json!({"effects":101}),
        json!({"effects_delta":-101}),
        json!({"music_delta":101}),
        json!({"music":40.5}),
        json!({"music":null}),
        json!({"music":80,"music_delta":5}),
        json!({"effects":0,"effects_delta":0}),
        json!({"mute":"no"}),
        json!({"track":"other.ogg"}),
        json!({"zoom":7}),
        json!({"zoom":401}),
        json!({"zoom":80,"zoom_delta":10}),
        json!({"zoom_delta":-101}),
        json!({"sky":"unlisted"}),
        json!({"snap":1}),
        json!({"mic":true}),
        json!({"approve":true}),
    ] {
        reject(&mut b, "adjust_view", args);
    }
}
