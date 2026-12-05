//! `max_car_routes` by hand, counted per pair (`max_car_routes_per = "pair"`) and per traveller
//! (the default).
//!
//! One pair, O to D, by three routes of two links at 50 km/h: via A, 2 × 1 000 m, 144 s free,
//! its first link `oa` 600 veh/h; via B, 2 × 1 100 m, 158.4 s free, its first link `ob` 600
//! veh/h; via C, 2 × 1 200 m, 172.8 s free, ample. Besides the pair's 1 800 cars an hour, two
//! other pairs, O to A and O to B, send 600 cars an hour each over `oa` and `ob`: each link is at
//! its capacity before any of the pair's cars, so a car of the pair on it starts a queue that
//! grows for the rest of the hour. Time alone, the least cost. Iteration 0: the pair finds A
//! (the free-flow fastest). A then queues and B does not, so at iteration 1 the search finds B.
//! The chance of being offered a new choice is below 1 for every traveller, so some of the pair
//! stay on A (5 cars over the hour would do: A's 28.8 s is 4.8 headways of 6 s) while others
//! move to B; both links then carry more than their capacity, so
//! their queues grow, and once A's delay passes 28.8 s and B's 14.4 s, C is the fastest: the
//! search finds it at iteration 2. So the pair holds A, then B, then C, unless the limit stops it.
//! Per pair: at 1 it holds A alone, at 2 A and B, at 3 all three. Per traveller: every traveller
//! of the pair drives, and a route found for a set at the limit takes the place of a car route
//! the traveller does not drive; at 1 there is none, so every set keeps A alone; at 2 a set
//! holding A and B that finds C keeps the one driven and takes C in place of the other, so the
//! pair's sets hold all three routes and none more than two. No other route joins O to D, so a
//! limit of 3 or more is never reached and changes nothing, counted either way (invariance).

mod common;

use std::collections::BTreeSet;

use common::{TIME_ONLY, at, car_link, demand, link, network, stream, time_only};
use openmobisim_demand::input::TripRow;
use openmobisim_graph::network::{LinkRow, Network};
use openmobisim_loop::parameters::{CarRoutesPer, ChoiceModel, Parameters};
use openmobisim_loop::run::{Run, run};
use openmobisim_types::ids::{EntityId, LinkId, TripId};
use openmobisim_types::mode::{Mode, ModeSet};
use openmobisim_types::time::Second;

fn three_routes() -> Network {
    network(
        &[
            ("O", 0.0, 0.0),
            ("A", 1_000.0, 100.0),
            ("B", 1_000.0, 0.0),
            ("C", 1_000.0, -100.0),
            ("D", 2_000.0, 0.0),
        ],
        &[
            ("oa", "O", "A", car_link(1_000.0, 50.0, 600.0)),
            ("ad", "A", "D", car_link(1_000.0, 50.0, 36_000.0)),
            ("ob", "O", "B", car_link(1_100.0, 50.0, 600.0)),
            ("bd", "B", "D", car_link(1_100.0, 50.0, 36_000.0)),
            ("oc", "O", "C", car_link(1_200.0, 50.0, 36_000.0)),
            ("cd", "C", "D", car_link(1_200.0, 50.0, 36_000.0)),
        ],
    )
}

/// The run of the pair and the two other pairs with `max_car_routes` at `limit` counted `per`,
/// ten iterations.
fn run_with(net: &Network, limit: u32, per: CarRoutesPer) -> Run {
    let mut rows = stream(net, "t", "O", "D", 1_800.0, 1.0, Second(0));
    rows.extend(stream(net, "a", "O", "A", 600.0, 1.0, Second(0)));
    rows.extend(stream(net, "b", "O", "B", 600.0, 1.0, Second(0)));
    let dem = demand(net, &rows);
    let p = Parameters { max_car_routes: limit, max_car_routes_per: per, ..time_only(10) };
    run(net, &dem, None, (Second(0), Second(7_200)), &p).expect("a run")
}

/// The routes of the pair O to D in any set, each named by its last link (the other pairs'
/// routes end at A or B).
fn held(net: &Network, r: &Run) -> BTreeSet<&'static str> {
    let last: Vec<LinkId> = (0..r.trips.departure.len())
        .flat_map(|i| r.set(TripId::from_index(i)).iter())
        .filter(|a| a.mode == Mode::Car)
        .filter_map(|a| a.route().and_then(|links| links.last().copied()))
        .collect();
    ["ad", "bd", "cd"].into_iter().filter(|id| last.contains(&link(net, id))).collect()
}

/// The most car routes a set of the pair O to D holds: the pair's trips are the first 1 800.
fn most_in_a_set(r: &Run) -> usize {
    (0..1_800)
        .map(|i| r.set(TripId::from_index(i)).iter().filter(|a| a.mode == Mode::Car).count())
        .max()
        .unwrap_or(0)
}

#[test]
fn the_pair_holds_at_most_the_limit_and_without_it_all_three_routes() {
    let net = three_routes();
    let pair = CarRoutesPer::Pair;
    let all = run_with(&net, 100, pair);
    assert_eq!(held(&net, &all), BTreeSet::from(["ad", "bd", "cd"]), "the case finds all three");
    assert_eq!(
        held(&net, &run_with(&net, 1, pair)),
        BTreeSet::from(["ad"]),
        "1: the free-flow route"
    );
    assert_eq!(
        held(&net, &run_with(&net, 2, pair)),
        BTreeSet::from(["ad", "bd"]),
        "2: C never offered"
    );
}

#[test]
fn per_traveller_a_driver_keeps_its_route_and_a_set_at_the_limit_takes_the_new_route() {
    let net = three_routes();
    let per = CarRoutesPer::Traveller;
    let one = run_with(&net, 1, per);
    assert_eq!(held(&net, &one), BTreeSet::from(["ad"]), "1: every driver keeps A");
    let two = run_with(&net, 2, per);
    assert_eq!(held(&net, &two), BTreeSet::from(["ad", "bd", "cd"]), "2: C offered");
    assert_eq!(most_in_a_set(&two), 2, "2: no set holds more than two");
}

#[test]
fn a_limit_the_pair_never_reaches_changes_nothing() {
    let net = three_routes();
    for per in [CarRoutesPer::Pair, CarRoutesPer::Traveller] {
        let (three, many) = (run_with(&net, 3, per), run_with(&net, u32::MAX, per));
        assert_eq!(three.trips.arrival, many.trips.arrival);
        assert_eq!(three.trips.cost, many.trips.cost);
        assert_eq!(three.trips.mode, many.trips.mode);
        assert_eq!(three.iterations.len(), many.iterations.len());
    }
}

/// One pair by two routes of 2 000 m at 50 km/h, A = 1 003.6 + 996.4 m and B = 1 027.6 + 972.4
/// m, no queue: equal in exact arithmetic, but their free-flow times, summed from each departure
/// second in floating point, differ in the last place, one way for some seconds and the other
/// way for others (checked by hand in Python: A first at 185 of the 3 600 seconds, B at 58), so
/// at iteration 0 the pair's travellers find both routes.
fn two_tied_routes() -> Network {
    network(
        &[("O", 0.0, 0.0), ("A", 1_000.0, 50.0), ("B", 1_000.0, -50.0), ("D", 2_000.0, 0.0)],
        &[
            ("oa", "O", "A", car_link(1_003.6, 50.0, 36_000.0)),
            ("ad", "A", "D", car_link(996.4, 50.0, 36_000.0)),
            ("ob", "O", "B", car_link(1_027.6, 50.0, 36_000.0)),
            ("bd", "B", "D", car_link(2_000.0 - 1_027.6, 50.0, 36_000.0)),
        ],
    )
}

#[test]
fn a_travellers_first_car_route_is_never_refused_so_no_car_driver_is_left_without_one() {
    let net = two_tied_routes();
    let rows = stream(&net, "t", "O", "D", 3_600.0, 1.0, Second(0));
    let dem = demand(&net, &rows);
    let run_at = |limit: u32| {
        let p = Parameters {
            max_car_routes: limit,
            max_car_routes_per: CarRoutesPer::Pair,
            ..time_only(1)
        };
        run(&net, &dem, None, (Second(0), Second(7_200)), &p).expect("a run")
    };
    let first_links = |r: &Run| -> BTreeSet<LinkId> {
        (0..r.trips.departure.len())
            .flat_map(|i| r.set(TripId::from_index(i)).iter())
            .filter_map(|a| a.route().and_then(|links| links.first().copied()))
            .collect()
    };
    let free = run_at(u32::MAX);
    assert_eq!(first_links(&free).len(), 2, "the case: both routes found at iteration 0");
    let one = run_at(1);
    let without = (0..one.trips.departure.len())
        .filter(|&i| !one.set(TripId::from_index(i)).iter().any(|a| a.mode == Mode::Car))
        .count();
    assert_eq!(without, 0, "every car driver holds a car route");
    assert!(one.trips.finished.iter().all(|&f| f), "and every trip finishes");
    assert_eq!(first_links(&one).len(), 2, "both first routes kept: the pair above its limit");
}

/// One cyclist, T, from O to D at 1 800 s, open to car and bike: a 50 m path for bikes (12 s at
/// 15 km/h) and three car routes at 50 km/h of 2 × 1 000 m (A, 144 s free, its first link `o1`
/// 1 200 veh/h), 2 × 1 100 m (B, 158.4 s, `o2` 600 veh/h) and 2 × 1 200 m (C, 172.8 s, ample).
/// Besides, 3 600 cars an hour from O to E over the first hour, by X (`o1` then 1 000 m, 144 s)
/// or Y (`o2` then 1 000 m, 151.2 s). The logit, time alone at 20 per minute, the step exponent 1.
/// By hand, at the arrival rate of the cars on a link less its capacity, times the headway: at
/// iteration 0 every car takes X and T the bike (cost 4 against 48 by car); a car entering `o1`
/// at t then waits 2 t, so at iteration 1 T's search finds B. At iteration 1 half the cars are
/// offered a new choice and take Y, so `o1` and `o2` each get about 1 800 an hour: a car at t
/// waits about 0.5 t at `o1` and 2 t at `o2`, at T's 1 800 s A about 1 044 s and B 3 758 s, and
/// at iteration 2 T's search finds C. T holds the bike throughout, so both its car routes may go:
/// counted per traveller at 2, C takes the place of B, the costlier, not of A, the first found;
/// per pair at 2 (T alone in its pair), C is not offered; at 3, T holds all three. With the two
/// capacities swapped (`o1` 600 veh/h, `o2` 1 200), every car first waits 5 t at `o1`, then
/// about 2 t there and 0.5 t at `o2`: A about 3 744 s and B 1 058 s at T's 1 800 s, so C takes
/// the place of A, the costlier and the first found, not of B, the newest. A new route takes the
/// next draw address: A 0, the bike 1, B 2, C 3.
fn three_routes_and_a_path(first_veh_h: f64, second_veh_h: f64) -> Network {
    let path = LinkRow {
        modes: ModeSet::of(&[Mode::Bike]),
        lanes: None,
        car_speed_km_h: None,
        length_m: Some(50.0),
        capacity_veh_h: None,
        signal_at_downstream_end: false,
    };
    network(
        &[
            ("O", 0.0, 0.0),
            ("N1", 1_000.0, 100.0),
            ("N2", 1_000.0, 0.0),
            ("N3", 1_000.0, -100.0),
            ("D", 2_000.0, 0.0),
            ("E", 2_000.0, 1_000.0),
        ],
        &[
            ("o1", "O", "N1", car_link(1_000.0, 50.0, first_veh_h)),
            ("o2", "O", "N2", car_link(1_100.0, 50.0, second_veh_h)),
            ("o3", "O", "N3", car_link(1_200.0, 50.0, 36_000.0)),
            ("ad", "N1", "D", car_link(1_000.0, 50.0, 36_000.0)),
            ("bd", "N2", "D", car_link(1_100.0, 50.0, 36_000.0)),
            ("cd", "N3", "D", car_link(1_200.0, 50.0, 36_000.0)),
            ("xe", "N1", "E", car_link(1_000.0, 50.0, 36_000.0)),
            ("ye", "N2", "E", car_link(1_000.0, 50.0, 36_000.0)),
            ("path", "O", "D", path),
        ],
    )
}

/// T's set after three iterations with `max_car_routes` at `limit` counted `per`: each
/// alternative named by its last link and given with its draw address.
fn cyclists_set(net: &Network, limit: u32, per: CarRoutesPer) -> Vec<(&'static str, u32)> {
    let mut rows = stream(net, "x", "O", "E", 3_600.0, 1.0, Second(0));
    rows.push(TripRow {
        id: "t".to_string(),
        origin: at(0.0, 0.0),
        destination: at(2_000.0, 0.0),
        departure: Second(1_800),
        class: "default".to_string(),
        modes: ModeSet::of(&[Mode::Car, Mode::Bike]),
    });
    let dem = demand(net, &rows);
    let p = Parameters {
        max_car_routes: limit,
        max_car_routes_per: per,
        choice: ChoiceModel::Logit,
        step_exponent: 1.0,
        coefficients: vec![TIME_ONLY.map(|b| 20.0 * b)],
        ..time_only(3)
    };
    let r = run(net, &dem, None, (Second(0), Second(7_200)), &p).expect("a run");
    let names = ["ad", "bd", "cd", "path"];
    let t: TripId = dem.trip_ids().typed_id_of("t").expect("T's trip");
    r.set(t)
        .iter()
        .map(|a| {
            let last = a.route().and_then(<[LinkId]>::last).copied();
            let name = names.into_iter().find(|n| last == Some(link(net, n))).expect("a route");
            (name, a.draw)
        })
        .collect()
}

#[test]
fn per_traveller_a_new_route_takes_the_place_of_the_costliest_with_the_next_draw() {
    let net = three_routes_and_a_path(1_200.0, 600.0);
    let (traveller, pair) = (CarRoutesPer::Traveller, CarRoutesPer::Pair);
    assert_eq!(cyclists_set(&net, 3, traveller), [("ad", 0), ("path", 1), ("bd", 2), ("cd", 3)]);
    assert_eq!(cyclists_set(&net, 2, traveller), [("ad", 0), ("path", 1), ("cd", 3)], "B goes");
    assert_eq!(cyclists_set(&net, 2, pair), [("ad", 0), ("path", 1), ("bd", 2)]);
    let swapped = three_routes_and_a_path(600.0, 1_200.0);
    let set = cyclists_set(&swapped, 2, traveller);
    assert_eq!(set, [("cd", 3), ("path", 1), ("bd", 2)], "A goes");
}
