//! What a jump asks: the same leap at several speeds and with several hands in the air, and what each
//! costs by 300 m behind the take-off: gas, hands off, brake, and the best way to do one after the other.
//!
//! - `jumps`: every jump with level road behind it, then with a fall and with a climb there.

use race_master_sim::car::Controls;
use race_master_sim::car::Landing;
use race_master_sim::run::{Event, Run};
use race_master_sim::track::{Builder, Course};
use std::sync::Arc;

/// What somebody does in the air first and then, and when it changes (seconds).
type Hand = (&'static str, &'static str, f32);

fn hold(what: &str) -> Controls {
    match what {
        "gas" => Controls::new(0.0, 1.0, 0.0),
        "brake" => Controls::new(0.0, 0.0, 1.0),
        _ => Controls::new(0.0, 0.0, 0.0),
    }
}

struct Leap {
    landing: Landing,
    place: f32,
    speed: f32,
    time: f32,
}

fn leap(course: &Arc<Course>, lip: f32, speed: f32, (first, then, at): Hand) -> Option<Leap> {
    let mut run = Run::new(Arc::clone(course));
    run.put(lip - 40.0, speed);
    let mut landing: Option<(Landing, f32)> = None;
    for tick in 0..2000 {
        let controls = if landing.is_none() && run.car.flying() && run.car.along > lip - 10.0 {
            hold(if run.car.air < at { first } else { then })
        } else {
            hold("gas")
        };
        for event in run.tick(controls) {
            match event {
                Event::PutBack => return None,
                Event::Landed(new) => {
                    landing.get_or_insert((new, run.car.along - lip));
                }
                _ => {}
            }
        }
        if run.car.along >= lip + 300.0 {
            let (landing, place) = landing?;
            return Some(Leap {
                landing,
                place,
                speed: run.motion().speed(),
                time: tick as f32 / 100.0,
            });
        }
    }
    None
}

fn tell(name: &str, leap: Option<&Leap>) -> String {
    match leap {
        Some(leap) => format!(
            " | {name} {:.2} s ({:.2} s, {:.0} m, nose {:+.0}°, −{:.0}; {:.0})",
            leap.time,
            leap.landing.air,
            leap.place,
            leap.landing.off.to_degrees(),
            leap.landing.lost * 3.6,
            leap.speed * 3.6
        ),
        None => format!(" | {name} falls"),
    }
}

fn main() {
    let level = ["straight-2"; 3];
    let ways = [
        ("jump-1", level),
        ("jump-2", level),
        ("drop", level),
        ("jump-1", ["fall-in", "fall", "fall-out"]),
        ("jump-1", ["climb-in", "climb", "climb-out"]),
    ];
    let tables: Vec<String> = std::thread::scope(|scope| {
        let each = ways.map(|(jump, after)| scope.spawn(move || table(jump, after)));
        each.map(|table| table.join().expect("a table")).into()
    });
    println!("{}", tables.join("\n"));
}

/// Seconds to 300 m behind the edge at several speeds; in brackets the seconds in the air, the metres
/// flown, the nose against the road, the km/h that cost, and the km/h at the end.
fn table(jump: &str, after: [&str; 3]) -> String {
    let mut builder = Builder::new(12).with("start");
    for piece in ["straight-2", "straight-2", jump].iter().chain(&after) {
        builder = builder.with(piece);
    }
    for piece in ["straight-2", "straight-2", "straight-2", "finish"] {
        builder = builder.with(piece);
    }
    let course = Arc::new(builder.track.check().expect("a track"));
    let lip = course.begins[3] + 32.0;
    let mut text = format!("{jump}, then {after:?}\n");
    for speed in [35.0, 45.0, 55.0, 65.0, 75.0, 85.0] {
        text += &format!("{:4.0} km/h", speed * 3.6);
        let mut best: Option<(Leap, Hand)> = None;
        for first in ["gas", "off", "brake"] {
            let one = leap(&course, lip, speed, (first, first, 9.0));
            text += &tell(first, one.as_ref());
            for then in ["gas", "off", "brake"]
                .into_iter()
                .filter(|&then| then != first)
            {
                for i in 1..24 {
                    let hand = (first, then, i as f32 * 0.1);
                    let new = leap(&course, lip, speed, hand);
                    let better =
                        |new: &Leap| best.as_ref().is_none_or(|(old, _)| new.time < old.time);
                    if let Some(new) = new.filter(better) {
                        best = Some((new, hand));
                    }
                }
            }
        }
        if let Some((leap, (first, then, at))) = &best {
            text += &tell(&format!("best {first}, {at:.1} s on {then}"), Some(leap));
        }
        text.push('\n');
    }
    text
}
