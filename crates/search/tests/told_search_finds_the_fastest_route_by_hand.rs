//! By hand: a search told a known arrival finds the fastest route, on small networks each built
//! so that one part of the bound over the worst links decides the answer. In the car cases a
//! stranger sets out from O at 100 s to D, told the arrival of a slower route it holds, and a
//! millionth of a second, as the loop tells it, on a new search (so the destination's backward
//! search starts afresh); then untold. Every answer, at every setting of the worst links,
//! among them none (the free-flow bound), is the route and the arrival derived here.
//!
//! One-way links of one lane at 50 km/h (0.072 s a metre); at 360 veh/h a headway of 10 s, at
//! 1 800 veh/h of 2 s. `k` cars entering one link at the same instant leave one headway apart.

mod common;

use common::{VALUES, at, car_link, loaded, vehicle, window};
use openmobisim_graph::network::{LinkRow, Network, NetworkBuilder};
use openmobisim_loading::input::Vehicle;
use openmobisim_loading::link_times::{LinkTimes, Reader};
use openmobisim_search::search::{Query, Search, Worst};
use openmobisim_types::ids::LinkId;
use openmobisim_types::mode::{Mode, ModeSet};
use openmobisim_types::units::Duration;

/// A network of `nodes` along a line and `links` (id, upstream, downstream, metres, veh/h).
fn build(nodes: &[&str], links: &[(&str, &str, &str, f64, f64)]) -> Network {
    let mut b = NetworkBuilder::new();
    for (x, name) in (0_u32..).zip(nodes) {
        b.add_node(*name, at(100.0 * f64::from(x), 0.0));
    }
    for &(id, from, to, metres, veh_h) in links {
        b.add_link(id, from, to, car_link(metres, veh_h));
    }
    b.build(VALUES).expect("the network builds")
}

/// The link of external id `id`.
fn link(net: &Network, id: &str) -> LinkId {
    net.link_ids().typed_id_of(id).expect("a link of the network")
}

/// A stranger's car from O to D setting out at 100 s, asked told `known` on a new search and then
/// untold, at each of `settings` (links, bin in seconds), whose worst links are `worst_links`:
/// every answer must be `route`, arriving at `arrival` (within 1e-9 s).
fn hold(
    net: &Network,
    times: &LinkTimes,
    settings: &[((u32, u32), &[&str])],
    known: f64,
    (route, arrival): (&[&str], f64),
) {
    let node = |id: &str| net.node_ids().typed_id_of(id).expect("a node of the network");
    let want: Vec<LinkId> = route.iter().map(|l| link(net, l)).collect();
    let query = Query {
        origin: node("O"),
        destination: node("D"),
        mode: Mode::Car,
        departure: Duration(100.0),
        trip: None,
        known: None,
    };
    for &((links, bin), worst_links) in settings {
        let read = times.clone().with_worst(links, bin);
        let mut expected: Vec<LinkId> = worst_links.iter().map(|l| link(net, l)).collect();
        let mut held = read.worst().to_vec();
        expected.sort();
        held.sort();
        assert_eq!(held, expected, "{links} worst links at most: which");
        let worst = Worst::new(net, &read);
        let mut search = Search::over(net, &read, &worst);
        for asked in [Query { known: Some(Duration(known)), ..query }, query] {
            let at = format!("{links} worst links, bins of {bin} s, told {:?}", asked.known);
            let got = search.fastest(&asked).unwrap_or_else(|| panic!("{at}: no route"));
            let time = got.arrival.get();
            assert_eq!(got.links, want, "{at}: another route, arriving at {time} s");
            assert!((time - arrival).abs() < 1e-9, "{at}: arrives at {time} s, not {arrival} s");
        }
    }
}

/// The bound from a worst link's downstream end is sought as far as the known arrival allows.
///
/// Route A: O to U (a, 200 m, 14.4 s), the worst link w from U to V (200 m, 14.4 s, 360 veh/h),
/// then four links of 1 000 m (72 s each) from V to D: 288 s. Route B: O to D by b (5 000 m,
/// 360 s). Two cars enter w at 0 s and leave at 14.4 and 24.4 s: w holds the loading's one delay
/// (10 s) and is its one worst link at any setting of one link or more.
///
/// The stranger enters w at 114.4 s, long after both cars (one headway after the second's exit
/// is 34.4 s), leaves it at 128.8 s and reaches D at 128.8 + 288 = 416.8 s; by B at 460 s. Told
/// B's arrival, it must still find A. w's downstream end V is 288 s from D, more than half the
/// 360 s the known arrival leaves after the departure: a bound sought only half as far would not
/// reach V, count w as no way, and the search would answer B.
#[test]
fn a_worst_link_whose_downstream_end_is_far_from_the_destination_is_counted() {
    let net = build(
        &["O", "U", "V", "C1", "C2", "C3", "D"],
        &[
            ("a", "O", "U", 200.0, 1_800.0),
            ("w", "U", "V", 200.0, 360.0),
            ("c1", "V", "C1", 1_000.0, 1_800.0),
            ("c2", "C1", "C2", 1_000.0, 1_800.0),
            ("c3", "C2", "C3", 1_000.0, 1_800.0),
            ("c4", "C3", "D", 1_000.0, 1_800.0),
            ("b", "O", "D", 5_000.0, 1_800.0),
        ],
    );
    let w = link(&net, "w");
    let times = loaded(
        &net,
        &[vehicle(0, Mode::Car, &[w], 0), vehicle(1, Mode::Car, &[w], 0)],
        window(300, 3_600),
    );
    let (exit, _) = times.exit(w, Mode::Car, Duration(0.0), Reader::stranger());
    assert!(
        (exit.get() - 34.4).abs() < 1e-9,
        "a stranger entering w at 0 s leaves at {} s",
        exit.get()
    );
    let b = times.route_time(&[link(&net, "b")], Mode::Car, Duration(100.0), Reader::stranger());
    assert!((100.0 + b.get() - 460.0).abs() < 1e-9, "route B arrives at {} s", 100.0 + b.get());
    let settings: [((u32, u32), &[&str]); 5] = [
        ((0, 20), &[]),
        ((1, 20), &["w"]),
        ((30, 1), &["w"]),
        ((30, 20), &["w"]),
        ((30, 300), &["w"]),
    ];
    hold(&net, &times, &settings, 460.0 + 1e-6, (&["a", "w", "c1", "c2", "c3", "c4"], 416.8));
}

/// The way round a worst link is sought as far as the way over it takes.
///
/// O to U by a (200 m, 14.4 s). From U to D: the worst link w (1 000 m, 72 s, 360 veh/h); the
/// long link f (2 500 m, 180 s); and the way round, x1 (150 m, 10.8 s), x2 (850 m, 61.2 s) and
/// x3 (1 000 m, 72 s): 144 s. O to D directly by b (2 500 m, 180 s). On w, 21 cars enter at 0 s
/// and leave at 72, 82, ..., 272 s; one more enters every 10 s from 10 to 600 s, the one at
/// 10 j leaving at 272 + 10 j (behind the car before it): every car from the 21st takes 272 s.
/// The floor of every bin of 20 s from 20 s to 600 s is 252 s: a car entering after a car that
/// entered at 10 j leaves no sooner than the car before that one, at 262 + 10 j, and the end
/// of its part of the bin is at most 10 j + 10.
///
/// The stranger is at U at 114.4 s. Over w it is behind the 32 cars entered by 110 s, the last
/// leaving at 382 s: it leaves at 392 s, its held arrival. By f it arrives at 294.4 s; the way
/// round at 114.4 + 144 = 258.4 s, the fastest; by b at 280 s. Told 392 s, w can be entered from
/// 114.4 s to 392 − 252 = 140 s, at its floor of 252 s: the bound from U over w is 252 s, and
/// round it 144 s, which the destination's backward search must find although x1's downstream
/// end is 133.2 s from D, more than half of 252 s. A bound sought half as far leaves U the 180 s
/// of f, U's key 294.4 s, and the search answers b at 280 s.
#[test]
fn the_way_round_a_worst_link_is_sought_as_far_as_the_way_over_it() {
    let net = build(
        &["O", "U", "X1", "X2", "D"],
        &[
            ("a", "O", "U", 200.0, 1_800.0),
            ("w", "U", "D", 1_000.0, 360.0),
            ("f", "U", "D", 2_500.0, 1_800.0),
            ("x1", "U", "X1", 150.0, 1_800.0),
            ("x2", "X1", "X2", 850.0, 1_800.0),
            ("x3", "X2", "D", 1_000.0, 1_800.0),
            ("b", "O", "D", 2_500.0, 1_800.0),
        ],
    );
    let (a, w) = (link(&net, "a"), link(&net, "w"));
    let mut cars: Vec<Vehicle> = (0..21).map(|k| vehicle(k, Mode::Car, &[w], 0)).collect();
    cars.extend((1..=60).map(|j| vehicle(20 + j, Mode::Car, &[w], 10 * j)));
    let times = loaded(&net, &cars, window(300, 3_600));
    let held = times.route_time(&[a, w], Mode::Car, Duration(100.0), Reader::stranger()).get();
    assert!((100.0 + held - 392.0).abs() < 1e-9, "over w at {} s", 100.0 + held);
    let floors = times.clone().with_worst(1, 20);
    for bin in 1..30 {
        let floor = floors.least(0, bin, bin);
        assert!((floor - 252.0).abs() < 1e-9, "the floor of bin {bin}: {floor} s");
    }
    let settings: [((u32, u32), &[&str]); 3] =
        [((0, 20), &[]), ((1, 20), &["w"]), ((30, 20), &["w"])];
    hold(&net, &times, &settings, 392.0 + 1e-6, (&["a", "x1", "x2", "x3"], 258.4));
}

/// The least time of a worst link is the least over every bin of its window, not its first.
///
/// O to U by a (200 m, 14.4 s, 360 veh/h), U to D by w (1 000 m, 72 s, 360 veh/h), O to D
/// directly by b (4 500 m, 324 s). On w, 30 cars enter at 0 s and leave at 72, 82, ..., 362 s:
/// 10 (0 + 1 + ... + 29) = 4 350 s of delay, the worst link. On a, 10 cars enter at 100 s and
/// leave at 114.4, ..., 204.4 s: 450 s of delay, the second.
///
/// The stranger leaves O at 100 s behind the 10 cars on a: at U at 204.4 + 10 = 214.4 s; on w
/// behind all 30: it leaves at 362 + 10 = 372 s, the fastest. By b: 424 s, its held arrival.
/// Told 424 s, w can be entered from 114.4 s (the free-flow time from O) to 424 − 72 = 352 s
/// (w's downstream end is D); its floor in the bin of 20 s starting at t is that of a traveller
/// behind all 30 cars, 352 − (t + 20) at least 72: 232 s in the bin of 100 to 120 s, falling to
/// the free-flow 72 s from the bin of 260 s. So its least time is 72 s. The floor of the window's
/// first bin alone (232 s) would put U's key at 214.4 + 232 = 446.4 s, after the known arrival:
/// the search would drop it and answer b.
#[test]
fn the_least_time_of_a_worst_link_is_over_every_bin_of_its_window() {
    let net = build(
        &["O", "U", "D"],
        &[
            ("a", "O", "U", 200.0, 360.0),
            ("w", "U", "D", 1_000.0, 360.0),
            ("b", "O", "D", 4_500.0, 1_800.0),
        ],
    );
    let (a, w) = (link(&net, "a"), link(&net, "w"));
    let mut cars: Vec<Vehicle> = (0..30).map(|k| vehicle(k, Mode::Car, &[w], 0)).collect();
    cars.extend((30..40).map(|k| vehicle(k, Mode::Car, &[a], 100)));
    let times = loaded(&net, &cars, window(300, 3_600));
    let at_u = times.route_time(&[a], Mode::Car, Duration(100.0), Reader::stranger()).get();
    assert!((100.0 + at_u - 214.4).abs() < 1e-9, "at U at {} s", 100.0 + at_u);
    let floors = times.clone().with_worst(1, 20);
    assert!((floors.least(0, 5, 5) - 232.0).abs() < 1e-9, "the floor of 100 to 120 s");
    assert!((floors.least(0, 5, 17) - 72.0).abs() < 1e-9, "the least of 100 to 360 s");
    let settings: [((u32, u32), &[&str]); 4] =
        [((0, 20), &[]), ((1, 20), &["w"]), ((2, 20), &["w", "a"]), ((30, 5), &["w", "a"])];
    hold(&net, &times, &settings, 424.0 + 1e-6, (&["a", "w"], 372.0));
}

/// A worst link reached only over two other worst links is counted.
///
/// O to M1 by w1 (200 m, 14.4 s), M1 to M2 by w2 (200 m, 14.4 s), M2 to D by w3 (1 000 m, 72 s),
/// each 360 veh/h with two cars entering at 0 s (10 s of delay each: three worst links); O to D
/// directly by b (3 500 m, 252 s). The stranger sets out long after the queues: over the three it
/// arrives at 100 + 14.4 + 14.4 + 72 = 200.8 s, by b at 352 s, its held arrival. Told 352 s, it
/// must count w3, which it can enter no earlier than 128.8 s, the free-flow time from O over w1
/// and w2: without the ways over other worst links, w3 has no instant and the search answers b.
#[test]
fn a_worst_link_behind_two_others_is_counted() {
    let net = build(
        &["O", "M1", "M2", "D"],
        &[
            ("w1", "O", "M1", 200.0, 360.0),
            ("w2", "M1", "M2", 200.0, 360.0),
            ("w3", "M2", "D", 1_000.0, 360.0),
            ("b", "O", "D", 3_500.0, 1_800.0),
        ],
    );
    let mut cars = Vec::new();
    for (k, id) in (0_u32..).zip(["w1", "w2", "w3"]) {
        cars.push(vehicle(2 * k, Mode::Car, &[link(&net, id)], 0));
        cars.push(vehicle(2 * k + 1, Mode::Car, &[link(&net, id)], 0));
    }
    let times = loaded(&net, &cars, window(300, 3_600));
    let all: &[&str] = &["w1", "w2", "w3"];
    let settings: [((u32, u32), &[&str]); 3] = [((0, 20), &[]), ((3, 20), all), ((30, 5), all)];
    hold(&net, &times, &settings, 352.0 + 1e-6, (all, 200.8));
}

/// For bikes: a bike rides over a worst link at its own time, on a search that knows the worst
/// links. P to U by a cycle path p (bike and walk, 1 000 m: 240 s at 15 km/h), U to D by the
/// street w (1 000 m, 360 veh/h; a bike rides it in 240 s), on which two cars enter at 0 s (10 s
/// of delay: the worst link). A bike leaves P at 100 s and arrives at 100 + 240 + 240 = 580 s,
/// untold and told 580 s: the worst links are a car's, and a bike's bound is its free-flow time
/// over every link it may ride.
#[test]
fn a_bike_rides_over_a_worst_link_reached_by_a_cycle_path() {
    let path = LinkRow {
        modes: ModeSet::of(&[Mode::Bike, Mode::Walk]),
        lanes: None,
        car_speed_km_h: None,
        length_m: Some(1_000.0),
        capacity_veh_h: None,
        signal_at_downstream_end: false,
    };
    let mut b = NetworkBuilder::new();
    for (x, name) in [(0.0, "P"), (1_000.0, "U"), (2_000.0, "D")] {
        b.add_node(name, at(x, 0.0));
    }
    b.add_link("p", "P", "U", path);
    b.add_link("w", "U", "D", car_link(1_000.0, 360.0));
    let net = b.build(VALUES).expect("the network builds");
    let node = |id: &str| net.node_ids().typed_id_of(id).expect("a node of the network");
    let (p, w) = (link(&net, "p"), link(&net, "w"));
    let cars = [vehicle(0, Mode::Car, &[w], 0), vehicle(1, Mode::Car, &[w], 0)];
    let read = loaded(&net, &cars, window(300, 3_600)).with_worst(30, 20);
    assert_eq!(read.worst(), &[w], "w is the worst link");
    let worst = Worst::new(&net, &read);
    let mut search = Search::over(&net, &read, &worst);
    let query = Query {
        origin: node("P"),
        destination: node("D"),
        mode: Mode::Bike,
        departure: Duration(100.0),
        trip: None,
        known: None,
    };
    for asked in [Query { known: Some(Duration(580.0 + 1e-6)), ..query }, query] {
        let route =
            search.fastest(&asked).unwrap_or_else(|| panic!("told {:?}: no route", asked.known));
        assert_eq!(route.links, vec![p, w], "told {:?}", asked.known);
        let time = route.arrival.get();
        assert!((time - 580.0).abs() < 1e-9, "told {:?}: arrives at {time} s", asked.known);
    }
}
