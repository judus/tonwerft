use super::{authored_cutoff, definition, prepare_bass};

#[test]
fn bridge_matches_the_exported_rack_instrument_and_automates_live_cutoff() -> Result<(), String> {
    let mut standalone = definition()?
        .prepare(48_000)
        .map_err(|err| err.to_string())?;
    let mut plugin = prepare_bass(48_000)?;
    assert!(authored_cutoff()? > 500.0);
    assert!(plugin.note_on(48, 100));
    standalone
        .note_on_with_velocity(48, 100)
        .map_err(|err| err.to_string())?;
    for i in 0..4_800 {
        if i == 1_123 {
            assert!(plugin.set_cutoff(240.0));
            standalone
                .set_filter_cutoff(4, 240.0)
                .map_err(|err| err.to_string())?;
        }
        let [left, right] = standalone.render_frame();
        let sample = plugin.render();
        assert_eq!(
            [left.to_bits(), right.to_bits()],
            [sample.left.to_bits(), sample.right.to_bits()]
        );
    }
    assert!(plugin.reset());
    assert!(plugin.render().left.abs() < f64::EPSILON);
    Ok(())
}
