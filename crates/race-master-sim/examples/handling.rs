//! Measures the car and prints the tables of `docs/handling.md`.
//!
//! `cargo run --release --example handling [table|joins]`

use race_master_sim::proving::{Handling, crossings};
use race_master_sim::surface::Surface;

fn main() {
    let what = std::env::args().nth(1).unwrap_or_else(|| "table".into());
    if what == "table" {
        print!("| Surface |");
        for (name, unit, _) in Handling::COLUMNS {
            print!(" {name} ({unit}) |");
        }
        println!("\n|{}", " --- |".repeat(Handling::COLUMNS.len() + 1));
        for surface in Surface::ALL {
            print!("| {} |", surface.name());
            for value in Handling::measure(surface).row() {
                print!(" {value:.2} |");
            }
            println!();
        }
        return;
    }
    for surface in Surface::ALL {
        let all = crossings(surface);
        let bad: Vec<_> = all.iter().filter(|c| c.possible && !c.through).collect();
        let not = all.iter().filter(|c| !c.possible).count();
        println!(
            "{}: {} crossings, {not} that no car can do, {} not through",
            surface.name(),
            all.len(),
            bad.len()
        );
        for c in &bad {
            println!("  {:?} skill {} at {:.0}", c.pieces, c.skill, c.speed);
        }
        let mut hard: Vec<_> = all.iter().filter(|c| c.through).collect();
        hard.sort_by(|a, b| b.knock.total_cmp(&a.knock));
        for c in hard.iter().take(12) {
            println!(
                "  knock {:.2} {:?} skill {} at {:.0}",
                c.knock, c.pieces, c.skill, c.speed
            );
        }
        hard.sort_by(|a, b| b.jolt.total_cmp(&a.jolt));
        for c in hard.iter().take(12) {
            println!(
                "  jolt {:.2} {:?} skill {} at {:.0}",
                c.jolt, c.pieces, c.skill, c.speed
            );
        }
    }
}
