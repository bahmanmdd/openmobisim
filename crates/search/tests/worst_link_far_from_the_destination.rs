//! By hand: a told search that is the first to its destination finds the route over a worst
//! link whose far end is more than half the known time from the destination.
//!
//! One-way car links at 50 km/h (0.072 s a metre). Route A: O to U (200 m, 14.4 s), the link w
//! from U to V (200 m, 14.4 s, 360 veh/h: a headway of 10 s), then four links of 1 000 m (72 s
//! each) from V to D. Route B: one link of 5 000 m (360 s) from O to D. Two cars of the loading
//! enter w at 0 s: they leave at 14.4 and 24.4 s, so w holds the loading's only delay (10 s)
//! and is its one worst link at any setting of one link or more.
//!
//! A stranger sets out from O at 100 s. By A it enters w at 114.4 s, after both cars have left
//! (24.4 + 10 = 34.4 s is long past), leaves it at 128.8 s and reaches D at 128.8 + 288 =
//! 416.8 s; by B at 100 + 360 = 460 s. The fastest route is A, arriving at 416.8 s.
//!
//! Told the arrival of B (460 s, and a millionth of a second, as the loop tells a traveller
//! holding B), the search must still find A. It is asked of a new search, so that its bound
//! from w's far end V, 288 s from D, is sought in the destination's backward search from
//! scratch: 288 s is more than half the 360 s the known arrival leaves, so a bound sought only
//! half as far would not reach V, count w as no way, and the search would answer B. Then it is
//! asked untold, and the answer is A again. At five settings of the worst links, among them
//! none (the free-flow bound).
//!
//! For bikes: a bike reads no queue and is never told; its routes are judged in
//! `networkx_routes.rs`.

mod common;

use common::{VALUES, at, car_link, loaded, vehicle, window};
use openmobisim_graph::network::{Network, NetworkBuilder};
use openmobisim_loading::link_times::Reader;
use openmobisim_search::search::{Query, Search, Worst};
use openmobisim_types::mode::Mode;
use openmobisim_types::units::Duration;

/// The settings of the worst links: how many links at most, and the width of their bins in
/// seconds.
const SETTINGS: [(u32, u32); 5] = [(0, 20), (1, 20), (30, 1), (30, 20), (30, 300)];

/// The network of the header: its nodes along a line, its links by name.
fn network() -> Network {
    let mut b = NetworkBuilder::new();
    for (name, x) in [("O", 0.0), ("U", 200.0), ("V", 400.0), ("C1", 1_400.0), ("C2", 2_400.0)]
        .into_iter()
        .chain([("C3", 3_400.0), ("D", 4_400.0)])
    {
        b.add_node(name, at(x, 0.0));
    }
    let links = [
        ("a", "O", "U", 200.0, 1_800.0),
        ("w", "U", "V", 200.0, 360.0),
        ("c1", "V", "C1", 1_000.0, 1_800.0),
        ("c2", "C1", "C2", 1_000.0, 1_800.0),
        ("c3", "C2", "C3", 1_000.0, 1_800.0),
        ("c4", "C3", "D", 1_000.0, 1_800.0),
        ("b", "O", "D", 5_000.0, 1_800.0),
    ];
    for (id, from, to, metres, veh_h) in links {
        b.add_link(id, from, to, car_link(metres, veh_h));
    }
    b.build(VALUES).expect("the network builds")
}

#[test]
fn the_first_told_search_to_a_destination_finds_the_route_over_a_worst_link_far_from_it() {
    let net = network();
    let link = |id: &str| net.link_ids().typed_id_of(id).expect("a link of the network");
    let node = |id: &str| net.node_ids().typed_id_of(id).expect("a node of the network");
    let w = link("w");
    let cars = [vehicle(0, Mode::Car, &[w], 0), vehicle(1, Mode::Car, &[w], 0)];
    let times = loaded(&net, &cars, window(300, 3_600));
    // The queue on w: a stranger entering it at 0 s is behind both cars, one headway after
    // the second car's exit at 24.4 s.
    let (exit, _) = times.exit(w, Mode::Car, Duration(0.0), Reader::stranger());
    assert!((exit.get() - 34.4).abs() < 1e-9, "a stranger leaves w at {} s", exit.get());
    let a: Vec<_> = ["a", "w", "c1", "c2", "c3", "c4"].map(link).to_vec();
    let query = Query {
        origin: node("O"),
        destination: node("D"),
        mode: Mode::Car,
        departure: Duration(100.0),
        trip: None,
        known: None,
    };
    let held = times.route_time(&[link("b")], Mode::Car, Duration(100.0), Reader::stranger());
    assert!((100.0 + held.get() - 460.0).abs() < 1e-9, "route B arrives at {} s", held.get());
    let known = Duration(100.0 + held.get() + 1e-6);
    for (links, bin) in SETTINGS {
        let read = times.clone().with_worst(links, bin);
        let expect_worst = if links == 0 { vec![] } else { vec![w] };
        assert_eq!(read.worst(), expect_worst.as_slice(), "{links} worst links: w alone");
        let worst = Worst::new(&net, &read);
        let mut search = Search::over(&net, &read, &worst);
        for asked in [Query { known: Some(known), ..query }, query] {
            let at = format!("{links} worst links, bins of {bin} s, told {:?}", asked.known);
            let route = search.fastest(&asked).unwrap_or_else(|| panic!("{at}: no route"));
            assert_eq!(route.links, a, "{at}: not route A");
            let arrival = route.arrival.get();
            assert!((arrival - 416.8).abs() < 1e-9, "{at}: arrives at {arrival} s, not 416.8 s");
        }
    }
}
