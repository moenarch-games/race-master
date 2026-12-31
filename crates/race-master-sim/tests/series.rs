//! The tracks that come with the game: all can be driven, and they grow.

use race_master_sim::driver::SKILLS;
use race_master_sim::pilot::Search;
use race_master_sim::replay::Attempt;
use race_master_sim::run::Run;
use race_master_sim::series::{SERIES, TOURS};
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
                let mut times: Vec<u32> = SKILLS
                    .iter()
                    .map(|&skill| {
                        let attempt = Attempt::new(fresh.clone(), skill);
                        let run = attempt.finish(&track);
                        run.unwrap_or_else(|t| panic!("{} {}: {t:?}", entry.name, skill.name))
                            .time
                    })
                    .collect();
                let plan = entry.plan(&fresh.course);
                let pilot = Search::known(track, fresh, plan).finish();
                let (_, run) = pilot.pilot().expect("the pilot finishes");
                times.push(run.time);
                assert!(
                    times[0] > times[1] && times[1] > times[2] && times[2] > times[3],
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
                // What the lists and the tours count with.
                assert_eq!(times, entry.times, "{}", entry.name);
            });
        }
    });
}

#[test]
fn every_track_is_in_one_tour() {
    let tracks: Vec<usize> = TOURS.iter().flat_map(|tour| tour.tracks.clone()).collect();
    assert_eq!(tracks, (0..SERIES.len()).collect::<Vec<_>>());
    for tour in &TOURS {
        let times = tour.times();
        assert!(
            times.is_sorted_by(|slow, fast| slow > fast),
            "{}",
            tour.name
        );
    }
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
        assert_eq!(Track::from_text(&track.to_text()), Ok(track));
    }
}

#[test]
fn the_series_goes_through_every_land() {
    let lands: Vec<&str> = SERIES.iter().map(|e| e.track().lies().id()).collect();
    let [sea, canyon, snow] = ["sea", "canyon", "snow"];
    let wanted = [sea, sea, sea, canyon, canyon, snow, sea, snow, snow, sea];
    assert_eq!(lands, wanted);
}

/// Texts of tracks as the versions before wrote them. They must open for ever: add one with every
/// change of the text, and never change one.
const OLD: [(&str, usize, usize, u64); 5] = [
    // Milestone 1: the road alone.
    (
        "t1g02000040000010d0cjg60g41r1g6a8408fj0883hc9070g80c2h00wa182051g00g0mj",
        31,
        0,
        9_883_416_739_115_740_062,
    ),
    // Milestone 2: a piece that stands apart, and things around it.
    (
        "t1g0200006000004gnkw7jj00903szy8aj.s1181yszr900200880z808m",
        5,
        2,
        17_991_827_194_981_982_285,
    ),
    // Milestone 3: ice, and pads at both sides.
    (
        "t1g0300006000000r3gch160w58a2r50r2ym",
        9,
        0,
        1_698_331_168_458_173_321,
    ),
    // Biomes: the land that was chosen, which is not part of the road.
    (
        "t1g0200006000004gnkw7jj00903szy8aj.s1181yszr900200880z808m.b104wg",
        5,
        2,
        17_991_827_194_981_982_285,
    ),
    // The pieces that the game shapes itself: half loops, up and down.
    (
        "t1g0300006000001050g2380r22t2sn10t7420m0r128",
        16,
        0,
        13_259_680_829_889_474_491,
    ),
];

#[test]
fn tracks_of_older_versions_still_open() {
    for (text, parts, scenery, print) in OLD {
        let track = Track::from_text(text).unwrap_or_else(|why| panic!("{text}: {why:?}"));
        let now = (track.parts.len(), track.scenery.len(), track.fingerprint());
        assert_eq!(now, (parts, scenery, print), "{text}");
    }
}
