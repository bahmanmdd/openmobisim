//! The bound over the worst links and the known arrival change no answer: on two congested
//! grids (`common::congested_grid`: weak links spread over the grid, and two rivers of weak
//! links no route gets round), every answer of the search, told a known arrival or not, at five
//! settings of its worst links, arrives at the instant a plain label-setting search written
//! here gives (Dijkstra 1959 on the arrival, with no bound and no known arrival, the reading
//! walked link by link and the tie rule of the search's documentation: the shorter in metres,
//! then fewer links, then the lower id of the last link), to the bit, by the route that plain
//! search finds, link for link: by the search's argument the bound and the known arrival change
//! no route.
//!
//! The queries, per grid: every third is a recorded car's own trip (its ends, its departure,
//! itself as the traveller) told the arrival of its own recorded route walked as itself, the
//! case of the loop; every third another recorded traveller's between two random nodes at a
//! random second of the first 3 000; every third a stranger's. Each is told, in turn: the plain
//! arrival to the bit, a millionth of a second later, up to 60 s later, up to 1 200 s later,
//! the arrival of the L-shaped route walked by its traveller (a route it holds), half a second
//! before the plain arrival and its own departure (nothing arrives by those two: the search is
//! run again untold); then it is asked untold. The told searches come first, so the first of
//! each query starts the bound of its destination afresh (consecutive queries go to different
//! destinations): a told search whose bound reads that search not yet run far is tested too.
//!
//! For bikes: a bike reads no queue, and its bound never counts a worst link (its free-flow
//! time is its exact time); the loop never tells it a known arrival. The search's bike routes
//! are judged against networkx in `networkx_routes.rs`, and a told bike over a worst link in
//! `told_search_finds_the_fastest_route_by_hand.rs`. These grids are loaded by car.

mod common;

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use common::{Draws, congested_grid, grid_node, l_route};
use openmobisim_graph::network::Network;
use openmobisim_loading::link_times::{LinkTimes, Reader};
use openmobisim_search::search::{Query, Route, Search, Worst};
use openmobisim_types::ids::{EntityId, LinkId, NodeId};
use openmobisim_types::mode::Mode;
use openmobisim_types::units::Duration;

/// The settings of the worst links the search's bound knows: how many links at most (0: none,
/// the free-flow bound), and the width of their bins in seconds.
const SETTINGS: [(u32, u32); 5] = [(0, 20), (10, 5), (30, 20), (100, 60), (30, 300)];

/// Queries per grid: few in a debug build, where a query costs many times more.
const QUERIES: u32 = if cfg!(debug_assertions) { 150 } else { 1_500 };

/// A node's label in the plain search: the earliest arrival found, the route's metres, links
/// and last link (for the tie rule), and the reader for the links out of the node.
#[derive(Clone, Copy)]
struct Label {
    arrival: f64,
    metres: f64,
    hops: u32,
    via: LinkId,
    reader: Reader,
}

/// The route and the arrival at `destination` of the plain label-setting search by car from
/// `origin`, setting out at `departure` (seconds since the window's start) as `reader`: the node
/// of least arrival settled next, each link out of it read at that arrival by the reader it
/// carries, a node's label replaced by an earlier arrival, or at the same arrival by the tie
/// rule; the route walked back along the link each label came by.
fn plain(
    net: &Network,
    times: &LinkTimes,
    (origin, destination): (NodeId, NodeId),
    departure: f64,
    reader: Reader,
) -> Route {
    let mut label: Vec<Option<Label>> = vec![None; net.node_count() as usize];
    let mut settled = vec![false; label.len()];
    let start = Label { arrival: departure, metres: 0.0, hops: 0, via: LinkId::NULL, reader };
    label[origin.index()] = Some(start);
    // Arrivals are at or after 0, where the order of their bits is their order.
    let mut queue = BinaryHeap::from([Reverse((departure.to_bits(), origin.raw()))]);
    while let Some(Reverse((_, raw))) = queue.pop() {
        let node = NodeId::new(raw);
        if settled[node.index()] {
            continue;
        }
        settled[node.index()] = true;
        let here = label[node.index()].expect("a queued node has a label");
        if node == destination {
            let mut links = Vec::new();
            let mut at = node;
            while let Some(Label { via, .. }) = label[at.index()].filter(|l| !l.via.is_null()) {
                links.push(via);
                at = net.upstream(via);
            }
            links.reverse();
            return Route { links, arrival: Duration(here.arrival) };
        }
        for &link in net.out_links(node) {
            let next = net.downstream(link);
            if !net.modes(link).contains(Mode::Car) || settled[next.index()] {
                continue;
            }
            let (exit, onward) = times.exit(link, Mode::Car, Duration(here.arrival), here.reader);
            let new = Label {
                arrival: exit.get(),
                metres: here.metres + net.length(link).get(),
                hops: here.hops + 1,
                via: link,
                reader: onward,
            };
            let key = |l: &Label| (l.arrival, l.metres, l.hops, l.via);
            let old = label[next.index()];
            if old.is_none_or(|old| key(&new) < key(&old)) {
                if old.is_none_or(|old| new.arrival < old.arrival) {
                    queue.push(Reverse((new.arrival.to_bits(), next.raw())));
                }
                label[next.index()] = Some(new);
            }
        }
    }
    panic!("{destination} cannot be reached from {origin}")
}

/// Ask [`QUERIES`] queries on one grid of each setting, told and untold, against the plain
/// search. How many of the queries between random nodes arrived over 1 s later than at free
/// flow, of how many.
fn against_the_plain_search(rivers: bool) -> (u32, u32) {
    let (net, cars, times) = congested_grid(rivers);
    let n = 30;
    let read: Vec<LinkTimes> =
        SETTINGS.iter().map(|&(links, bin)| times.clone().with_worst(links, bin)).collect();
    for (r, (links, _)) in read.iter().zip(SETTINGS) {
        // Every setting holds as many worst links as it asks for: the bound is tested.
        assert_eq!(r.worst().len(), links as usize, "rivers {rivers}: worst links");
    }
    let worst: Vec<Worst> = read.iter().map(|t| Worst::new(&net, t)).collect();
    let mut searches: Vec<Search> =
        read.iter().zip(&worst).map(|(t, w)| Search::over(&net, t, w)).collect();
    let mut draws = Draws::new(12);
    let (mut delayed, mut random) = (0, 0);
    for k in 0..QUERIES {
        let pick = &cars[draws.below(30_000) as usize];
        let (a, z) = ((draws.below(n), draws.below(n)), (draws.below(n), draws.below(n)));
        let (origin, destination, departure, trip, held) = match k % 3 {
            0 => {
                let o = net.upstream(pick.route[0]);
                let d = net.downstream(*pick.route.last().expect("a route"));
                (o, d, pick.departure.get(), Some(pick.trip), pick.route.clone())
            }
            kind => (
                grid_node(&net, a.0, a.1),
                grid_node(&net, z.0, z.1),
                f64::from(draws.below(3_000)),
                (kind == 1).then_some(pick.trip),
                l_route(&net, a, z),
            ),
        };
        let reader = trip.map_or_else(Reader::stranger, Reader::of);
        let route = plain(&net, &times, (origin, destination), departure, reader);
        let want = route.arrival.get();
        if k % 3 != 0 {
            let free: f64 = held.iter().map(|&l| net.free_flow_time(l, Mode::Car).get()).sum();
            random += 1;
            delayed += u32::from(want - departure > free + 1.0);
        }
        let walked =
            departure + times.route_time(&held, Mode::Car, Duration(departure), reader).get();
        let knowns = [
            want,
            want + 1e-6,
            want + 60.0 * draws.unit(),
            want + 1_200.0 * draws.unit(),
            walked + 1e-6,
            want - 0.5,
            departure,
        ];
        let query = Query {
            origin,
            destination,
            mode: Mode::Car,
            departure: Duration(departure),
            trip,
            known: None,
        };
        let q = format!(
            "rivers {rivers}, query {k} ({origin} to {destination} at {departure} s for {trip:?})"
        );
        for (search, (links, bin)) in searches.iter_mut().zip(SETTINGS) {
            for known in knowns.map(Some).into_iter().chain([None]) {
                let asked = Query { known: known.map(Duration), ..query };
                let at = format!("{q}, {links} worst links, bins of {bin} s, told {known:?}");
                let answer = search.fastest(&asked).unwrap_or_else(|| panic!("{at}: no route"));
                assert_eq!(
                    answer.arrival.get().to_bits(),
                    want.to_bits(),
                    "{at}: arrives at {} s, the plain search at {want} s",
                    answer.arrival.get()
                );
                assert_eq!(
                    answer.links, route.links,
                    "{at}: another route than the plain search's"
                );
            }
        }
    }
    (delayed, random)
}

#[test]
fn every_answer_told_or_not_at_every_setting_is_the_plain_searchs_route_and_arrival() {
    for rivers in [false, true] {
        let (delayed, random) = against_the_plain_search(rivers);
        // Without queues on the way the test would not test the bound: a guard, not an
        // expected value.
        assert!(5 * delayed >= random, "rivers {rivers}: only {delayed} of {random} delayed");
    }
}
