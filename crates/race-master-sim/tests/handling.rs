//! Holds the car to `docs/handling.md`, and drives it over every pair of pieces that can adjoin.

use race_master_sim::proving::{Handling, crossings};
use race_master_sim::surface::Surface;

#[test]
fn the_car_drives_as_the_table_says() {
    let table = include_str!("../../../docs/handling.md");
    let mut wrong = Vec::new();
    for surface in Surface::ALL {
        let row = table
            .lines()
            .find_map(|line| line.strip_prefix(&format!("| {} |", surface.name())))
            .unwrap_or_else(|| panic!("no row for {}", surface.name()));
        let told = row
            .split('|')
            .map(str::trim)
            .filter(|cell| !cell.is_empty());
        let told: Vec<f32> = told.map(|cell| cell.parse().expect("a number")).collect();
        let measured = Handling::measure(surface).row();
        assert_eq!(told.len(), measured.len());
        for (((name, unit, off), told), measured) in
            Handling::COLUMNS.iter().zip(told).zip(measured)
        {
            if (told - measured).abs() > *off {
                wrong.push(format!(
                    "{} {name}: {measured:.2} {unit}, the table says {told:.2} ± {off}",
                    surface.name()
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Nothing at a join may be felt: neither a knock on the body nor a jump of the wheels' load.
#[test]
fn every_two_pieces_that_can_adjoin_are_driven_over() {
    let mut wrong = Vec::new();
    for surface in Surface::ALL {
        for crossing in crossings(surface) {
            let felt = crossing.knock > KNOCK || crossing.jolt > JOLT;
            if crossing.possible && (!crossing.through || felt) {
                wrong.push(format!(
                    "{:?} on {} at {:.0} m/s: through {}, knock {:.2} m/s, jolt {:.2}",
                    crossing.pieces,
                    surface.name(),
                    crossing.speed,
                    crossing.through,
                    crossing.knock,
                    crossing.jolt
                ));
            }
        }
    }
    let (count, some) = (wrong.len(), wrong[..wrong.len().min(20)].join("\n"));
    assert!(count == 0, "{count} crossings:\n{some}");
}

/// Change of speed (m/s), and share of the car's weight from one tick to the next. The hardest is a
/// dip straight after a descent at 280 km/h with 1.7, which is the dip's own bend.
const KNOCK: f32 = 0.6;
const JOLT: f32 = 2.0;
