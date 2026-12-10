//! The floor of a worst link holds whoever reads: no reading of the link times is below
//! `LinkTimes::least` of the bin of its instant of entry, a property. On the two congested grids
//! of `common::congested_grid`, walks of routes: a recorded car's own route from its own
//! departure, the same 1, 7 or up to 300 s later, another car's route by that traveller, and
//! the same by a stranger; each walked link by link with `LinkTimes::exit`, carrying the reader
//! it returns, so that the readers that took a recorded car's place are among them. Every
//! reading is held against the floor at twelve settings: 30, 100 and every link with a queue as
//! worst links, in bins of 5, 20, 60 and 300 s. A reading is an exit less an entry, so rounding
//! alone puts it up to about 1e-12 s under a floor that is the free-flow time itself: counted
//! below from a billionth of a second.
//!
//! For bikes: a bike reads no queue, and its time on a link is its free-flow time, which no
//! floor is above (a floor is a car's and never below the car's free-flow time either).

mod common;

use common::{Draws, congested_grid};
use openmobisim_loading::link_times::{LinkTimes, Reader};
use openmobisim_types::ids::{EntityId, LinkId};
use openmobisim_types::mode::Mode;
use openmobisim_types::units::Duration;

/// The settings of the worst links: how many links at most (`u32::MAX`: every link with over a
/// second of delay that no car crossed twice), and the width of their bins in seconds.
const LINKS: [u32; 3] = [30, 100, u32::MAX];
const BINS: [u32; 4] = [5, 20, 60, 300];

/// Walks per grid: fewer in a debug build, where a reading costs many times more.
const WALKS: u32 = if cfg!(debug_assertions) { 2_000 } else { 20_000 };

/// One reading: the link, the instant of entry, the time it took and the link's free-flow time.
type Reading = (LinkId, f64, f64, f64);

/// The grid's link times, its count of links, and its readings.
fn readings(rivers: bool) -> (LinkTimes, usize, Vec<Reading>) {
    let (net, cars, times) = congested_grid(rivers);
    let mut draws = Draws::new(13);
    let mut out = Vec::new();
    for k in 0..WALKS {
        let own = &cars[draws.below(30_000) as usize];
        let other = &cars[draws.below(30_000) as usize];
        let (route, start, mut reader) = match k % 6 {
            0 => (&own.route, own.departure.get(), Reader::of(own.trip)),
            1 => (&own.route, own.departure.get() + 1.0, Reader::of(own.trip)),
            2 => (&own.route, own.departure.get() + 7.0, Reader::of(own.trip)),
            3 => (&own.route, own.departure.get() + 300.0 * draws.unit(), Reader::of(own.trip)),
            4 => (&other.route, other.departure.get() + 60.0 * draws.unit(), Reader::of(own.trip)),
            _ => (&other.route, other.departure.get() + 60.0 * draws.unit(), Reader::stranger()),
        };
        let mut t = start;
        for &link in route {
            let (exit, onward) = times.exit(link, Mode::Car, Duration(t), reader);
            out.push((link, t, exit.get() - t, net.free_flow_time(link, Mode::Car).get()));
            (t, reader) = (exit.get(), onward);
        }
    }
    (times, net.link_count() as usize, out)
}

#[test]
fn no_reading_whoever_reads_is_below_the_floor_of_its_bin_at_any_setting() {
    for rivers in [false, true] {
        let (times, link_count, readings) = readings(rivers);
        for (links, bin) in LINKS.into_iter().flat_map(|l| BINS.map(|b| (l, b))) {
            let floors = times.clone().with_worst(links, bin);
            let mut place = vec![None; link_count];
            for (k, link) in floors.worst().iter().enumerate() {
                place[link.index()] = Some(k);
            }
            let (mut below, mut tight) = (0, 0);
            for &(link, t, took, free) in &readings {
                let Some(k) = place[link.index()] else { continue };
                let at = floors.bin(Duration(t));
                let floor = floors.least(k, at, at);
                tight += usize::from(floor > free + 1e-9);
                below += usize::from(took < floor - 1e-9);
            }
            let at = format!("rivers {rivers}, {links} worst links, bins of {bin} s");
            assert_eq!(below, 0, "{at}: {below} readings below the floor of their bin");
            // Without floors above free flow the property would hold for nothing: a guard.
            assert!(tight > 0, "{at}: no reading with a floor above its free-flow time");
        }
    }
}
