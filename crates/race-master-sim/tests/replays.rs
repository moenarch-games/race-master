//! Stored runs: driven again they come out the same, and a change that would break them is noticed.

use race_master_sim::generate::{GENERATOR, Generator, Made, TrackId};
use race_master_sim::piece;
use race_master_sim::replay::{RULES, Recording, Refusal};
use race_master_sim::run::Run;
use std::sync::{Arc, LazyLock};

static MADE: LazyLock<Made> = LazyLock::new(|| {
    let id = TrackId { seed: 1, level: 1 };
    Generator::new(id).finish().0.expect("a track")
});

/// What a run of this very build comes to: rules, generator, the pieces' fingerprint, the times.
const KNOWN: (u16, u16, u32, [u32; 3]) = (1, 1, 869231621, [4177, 3297, 2984]);

#[test]
fn stored_runs_of_players_still_count() {
    let times = [0, 1, 2].map(|skill| MADE.runs[skill].time);
    let now = (RULES, GENERATOR, piece::fingerprint(), times);
    assert_eq!(
        now, KNOWN,
        "the car, the pieces or the generator changed. If that is meant, raise replay::RULES \
         (car, tyres, run, physics-engine) or generate::GENERATOR (other tracks) and write the \
         left side down as KNOWN"
    );
}

#[test]
fn a_stored_run_is_driven_again_to_the_same_time() {
    let fresh = Run::new(Arc::clone(&MADE.course));
    for recording in &MADE.runs {
        let stored = Recording::from_bytes(&recording.to_bytes()).expect("the same build");
        assert_eq!(&stored, recording);
        let run = stored.replay(fresh.clone()).expect("the same run");
        assert_eq!(run.finished, Some(recording.time));
        let again = stored.replay(fresh.clone()).expect("the same run");
        assert_eq!(run.state_hash(), again.state_hash());
    }
}

#[test]
fn a_run_of_another_version_or_a_damaged_one_is_refused() {
    let bytes = MADE.runs[0].to_bytes();
    let mut older = bytes.clone();
    older[4] ^= 0x80;
    assert_eq!(Recording::from_bytes(&older), Err(Refusal::OtherVersion));
    let mut other_pieces = bytes.clone();
    other_pieces[6] ^= 1;
    assert_eq!(
        Recording::from_bytes(&other_pieces),
        Err(Refusal::OtherVersion)
    );
    let mut damaged = bytes.clone();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 1;
    assert_eq!(Recording::from_bytes(&damaged), Err(Refusal::Damaged));
    assert_eq!(Recording::from_bytes(&bytes[..9]), Err(Refusal::Damaged));
    // Controls that do not lead to the finish at the time they claim.
    let mut wrong = MADE.runs[0].clone();
    wrong.controls[200].steer = 90;
    let fresh = Run::new(Arc::clone(&MADE.course));
    assert_eq!(wrong.replay(fresh).err(), Some(Refusal::OtherVersion));
}
