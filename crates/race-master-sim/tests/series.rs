//! The tracks that come with the game: all can be driven, and they grow.

use race_master_sim::driver::SKILLS;
use race_master_sim::replay::Attempt;
use race_master_sim::run::Run;
use race_master_sim::series::SERIES;
use race_master_sim::track::Track;
use std::sync::Arc;

#[test]
fn every_driver_finishes_every_track_of_the_series() {
    assert_eq!(SERIES.len(), 10);
    std::thread::scope(|scope| {
        for entry in SERIES.iter() {
            scope.spawn(|| {
                let track = entry.track();
                let course = track
                    .check()
                    .unwrap_or_else(|f| panic!("{}: {f:?}", entry.name));
                let fresh = Run::new(Arc::new(course));
                let times: Vec<u32> = SKILLS
                    .iter()
                    .map(|&skill| {
                        let attempt = Attempt::new(fresh.clone(), skill);
                        let run = attempt.finish(&track);
                        run.unwrap_or_else(|t| panic!("{} {}: {t:?}", entry.name, skill.name))
                            .time
                    })
                    .collect();
                assert!(
                    times[0] > times[1] && times[1] > times[2],
                    "{}: {times:?}",
                    entry.name
                );
                // A minute or so.
                let range = 1500..9000;
                assert!(
                    times.iter().all(|t| range.contains(t)),
                    "{}: {times:?}",
                    entry.name
                );
            });
        }
    });
}

#[test]
fn the_series_is_ten_different_tracks_that_can_be_sent_as_text() {
    let mut prints: Vec<u64> = SERIES
        .iter()
        .map(|entry| entry.track().fingerprint())
        .collect();
    prints.sort_unstable();
    prints.dedup();
    assert_eq!(prints.len(), SERIES.len());
    for entry in SERIES.iter() {
        let track = entry.track();
        assert_eq!(Track::from_text(&track.to_text()), Some(track));
    }
}
