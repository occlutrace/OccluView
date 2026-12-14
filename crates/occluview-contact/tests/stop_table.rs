//! The compiled stop table the shader reads. CPU/GPU agreement is checked in `occluview-render`.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use occluview_contact::{ContactScale, CLINICAL, LOAD_MAX_MM, MAX_CONTACT_STOPS, TIGHTNESS};

#[test]
fn the_table_is_the_shape_the_shader_reads() {
    let scale = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
    let table = scale.stop_table();
    assert_eq!(table.count, u32::try_from(TIGHTNESS.stops.len()).unwrap());
    for slot in table.count as usize..MAX_CONTACT_STOPS {
        assert_eq!(
            table.stops[slot], [0.0; 4],
            "unused slots are zeroed so a stale stop cannot be read"
        );
    }
    // Descending, as the shader's span search requires.
    for pair in table.stops[..table.count as usize].windows(2) {
        assert!(
            pair[0][0] > pair[1][0],
            "stops must descend: {} then {}",
            pair[0][0],
            pair[1][0]
        );
    }
    // `gap` is reserved and stays zero; the shader's two gap edges arrive as
    // `ramp[2]` and `ramp[3]`.
    assert_eq!(table.gap, [0.0, 0.0]);
    // The ramp restates the stops' ends and the law's gate.
    let far = table.stops[0][0];
    let deepest = table.stops[table.count as usize - 1][0];
    assert!(
        (f64::from(table.ramp[0]) - f64::from(far)).abs() < 1e-5,
        "ramp far end: {} against {far}",
        table.ramp[0]
    );
    assert!(
        (f64::from(table.ramp[1]) - f64::from(far - deepest)).abs() < 1e-5,
        "ramp span: {} against {}",
        table.ramp[1],
        far - deepest
    );
    assert!((f64::from(table.ramp[2]) - TIGHTNESS.paint_far_mm).abs() < 1e-6);
    assert!((f64::from(table.ramp[3]) - TIGHTNESS.far_fade_mm).abs() < 1e-6);
}

#[test]
fn the_ramp_puts_the_paint_gate_before_the_feather() {
    let table = ContactScale::new(&CLINICAL, CLINICAL.load_mm).stop_table();
    assert!(
        (f64::from(table.ramp[2]) - CLINICAL.paint_far_mm).abs() < 1e-6,
        "ramp[2] is the paint gate, not the feather: {}",
        table.ramp[2]
    );
    assert!(
        (f64::from(table.ramp[3]) - CLINICAL.far_fade_mm).abs() < 1e-6,
        "ramp[3] is the feather width, not the paint gate: {}",
        table.ramp[3]
    );
}

#[test]
fn only_penetration_stops_move_with_the_slider() {
    let base = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm).stop_table();
    let wide = ContactScale::new(&TIGHTNESS, LOAD_MAX_MM).stop_table();
    for index in 0..base.count as usize {
        let (base_mm, wide_mm) = (base.stops[index][0], wide.stops[index][0]);
        if TIGHTNESS.stops[index].0 >= 0.0 {
            assert_eq!(base_mm, wide_mm, "gap stop {index} moved");
            assert_eq!(
                base.stops[index][1..],
                wide.stops[index][1..],
                "gap stop {index} changed colour"
            );
        } else {
            assert!(
                wide_mm < base_mm,
                "penetration stop {index} did not scale: {wide_mm} against {base_mm}"
            );
            assert_eq!(
                base.stops[index][1..],
                wide.stops[index][1..],
                "the Oklab colour of a stop is the law's, not the slider's"
            );
        }
    }
}

#[test]
fn every_shipped_law_fits_the_table_the_shader_reads() {
    for law in [&TIGHTNESS, &CLINICAL] {
        assert!(
            law.stops.len() <= MAX_CONTACT_STOPS,
            "{} has {} stops; the shader reads at most {MAX_CONTACT_STOPS}",
            law.id,
            law.stops.len()
        );
        let table = ContactScale::new(law, law.load_mm).stop_table();
        assert_eq!(
            table.count as usize,
            law.stops.len(),
            "{}: stop_table must not drop a stop",
            law.id
        );
    }
}
