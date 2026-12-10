//! Stage 1, search: the best alternative per mode open to the traveller at the current costs
//! (for transit, at iteration 0 only, the earliest journey per number of rides, between any
//! stops in reach and from and to each of the nearest few alone), added to the traveller's set
//! if new; a car route under `max_car_routes`, counted per traveller (in place of the set's
//! costliest car route other than the one held, once the set holds the limit) or per
//! origin-destination pair (only while the pair holds fewer routes), a traveller's first car
//! route always; of the journeys at most `max_transit_journeys`, the cheapest.

use std::collections::HashSet;

use openmobisim_loading::link_times::LinkTimes;
use openmobisim_search::search::{Query, Route, fastest_many};
use openmobisim_transit::cheapest::{CostQuery, Weights, cheapest_by_rides_many};
use openmobisim_transit::raptor::{self, Journey, by_rides_many};
use openmobisim_types::ids::{LinkId, StopId, TransitRunId};
use openmobisim_types::mode::Mode;
use openmobisim_types::units::Duration;
use rayon::prelude::*;

use crate::alternative::{Alternative, Leg, path_sizes, price};
use crate::context::Context;
use crate::parameters::{
    CarRoutesPer, TRANSIT_ACCESS_MIN, TRANSIT_EGRESS_MIN, TRANSIT_FIRST_WAIT_MIN,
    TRANSIT_IN_VEHICLE_MIN, TRANSIT_TRANSFER_WAIT_MIN, TRANSIT_TRANSFER_WALK_MIN,
    TRANSIT_TRANSFERS,
};
use crate::whole;

/// The network modes the search runs for at `iteration`: cars every iteration; bikes and
/// walkers at iteration 0 only, since their link times never change.
fn modes_at(iteration: u32) -> &'static [Mode] {
    if iteration == 0 { &[Mode::Car, Mode::Bike, Mode::Walk] } else { &[Mode::Car] }
}

/// When a trip's search by `mode` sets out from its origin node, and the arrival at its
/// destination node it is told ([`Query::known`]). The trip leaves its door at `departure` and
/// walks `to_node` seconds to the origin node, and `to_door` seconds from the destination node
/// to its door. Told the arrival of the fastest alternative of the mode its `set` holds, whose
/// time runs door to door (a car route's is the last measure's, on the reading the search
/// reads), less the walk to the door, and a millionth of a second added against rounding; told
/// nothing for a set without the mode.
fn set_out_and_told(
    departure: f64,
    set: &[Alternative],
    mode: Mode,
    (to_node, to_door): (f64, f64),
) -> (Duration, Option<Duration>) {
    let held = set.iter().filter(|a| a.mode == mode).map(|a| a.time);
    let known = departure + held.fold(f64::INFINITY, f64::min) - to_door + 1e-6;
    (Duration(departure + to_node), known.is_finite().then_some(Duration(known)))
}

/// Per trip, the fastest route by `mode` at the reading, or `None` for a trip without the mode
/// or without a route. The search is told the arrival of the fastest route of the mode the
/// trip's set holds ([`set_out_and_told`]): it drops what cannot arrive by then.
fn routes_by(
    ctx: &Context<'_>,
    times: &LinkTimes,
    mode: Mode,
    sets: &[Vec<Alternative>],
) -> Vec<Option<Route>> {
    let mut who = Vec::new();
    let mut queries = Vec::new();
    for i in 0..ctx.trip_count() {
        let trip = ctx.trip(i);
        let Some((o, d)) = ctx.ends(i, mode) else { continue };
        who.push(i);
        let walks = (ctx.gap_walk(o.gap).get(), ctx.gap_walk(d.gap).get());
        let (departure, known) = set_out_and_told(ctx.departure[i], &sets[i], mode, walks);
        queries.push(Query {
            origin: o.node,
            destination: d.node,
            mode,
            departure,
            trip: Some(trip),
            known,
        });
    }
    let answers = fastest_many(ctx.network, times, &queries);
    let mut by_trip = vec![None; ctx.trip_count()];
    for (i, answer) in who.into_iter().zip(answers) {
        by_trip[i] = answer;
    }
    by_trip
}

/// The `n` stops of `list` with the least walk, nearest first, ties to the lower stop id; none
/// for a list of one stop, which the whole list's query already starts from alone.
fn nearest(list: &[(StopId, Duration)], n: usize) -> Vec<(StopId, Duration)> {
    if list.len() < 2 {
        return Vec::new();
    }
    let mut by_walk = list.to_vec();
    by_walk.sort_by(|a, b| a.1.get().total_cmp(&b.1.get()));
    by_walk.truncate(n);
    by_walk
}

/// What a second of each part of a journey costs class `class`, and a transfer: the class's
/// coefficients per minute over 60.
fn weights(ctx: &Context<'_>, class: usize) -> Weights {
    let b = &ctx.parameters.coefficients[class];
    Weights {
        first_wait: b[TRANSIT_FIRST_WAIT_MIN] / 60.0,
        in_vehicle: b[TRANSIT_IN_VEHICLE_MIN] / 60.0,
        transfer_wait: b[TRANSIT_TRANSFER_WAIT_MIN] / 60.0,
        transfer_walk: b[TRANSIT_TRANSFER_WALK_MIN] / 60.0,
        transfer: b[TRANSIT_TRANSFERS],
    }
}

/// Per trip, the journeys on the timetable by number of rides. The earliest (`by_rides`: for
/// each count of rides that reaches the door earlier than every smaller count, its earliest
/// journey): those between any stops of the trip's two lists, then those from each of the
/// `nearby_stops − 1` nearest stops of the origin alone, then those to each of the
/// `nearby_stops − 1` nearest stops of the destination alone. Then the cheapest for the
/// traveller's class between any stops of the two lists (`Cheapest::by_rides`: for each count
/// that makes a journey cheaper than every smaller count, its cheapest, the walks to and from
/// the stops priced with it). A journey found before is not repeated. Empty for a trip without
/// transit, without a stop in reach at either end, or without a journey.
fn journeys(ctx: &Context<'_>) -> Vec<Vec<Journey>> {
    let Some(timetable) = ctx.timetable else {
        return vec![Vec::new(); ctx.trip_count()];
    };
    let (n, max_rides) = (usize::from(ctx.parameters.nearby_stops) - 1, ctx.parameters.max_rides);
    let (mut who, mut queries) = (Vec::new(), Vec::new());
    let (mut who_cost, mut cost_queries, mut same_question) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..ctx.trip_count() {
        let trip = ctx.trip(i);
        let (access, egress) = (ctx.demand.access(trip), ctx.demand.egress(trip));
        if !ctx.modes[i].contains(Mode::Transit) || access.is_empty() || egress.is_empty() {
            continue;
        }
        let there = |walk: Duration| ctx.departure[i] + walk.get();
        let at = |&(stop, walk): &(StopId, Duration)| {
            (stop, ctx.start().saturating_add(whole(there(walk))))
        };
        let all: Vec<_> = access.iter().map(at).collect();
        same_question.push(queries.len());
        let mut ask = |access: Vec<_>, egress: Vec<_>| {
            who.push(i);
            queries.push(raptor::Query { access, egress, max_rides });
        };
        ask(all.clone(), egress.to_vec());
        for stop in nearest(access, n) {
            ask(vec![at(&stop)], egress.to_vec());
        }
        for stop in nearest(egress, n) {
            ask(all.clone(), vec![stop]);
        }
        // The cost of being at a stop of the origin's list: the walk to it, and the wait for
        // the whole second the traveller is there on.
        let (b, w) = (&ctx.parameters.coefficients[ctx.class[i]], weights(ctx, ctx.class[i]));
        let reach = |&(_, walk): &(StopId, Duration)| {
            let wait = f64::from(whole(there(walk))) - there(walk);
            b[TRANSIT_ACCESS_MIN] / 60.0 * walk.get() + w.first_wait * wait
        };
        who_cost.push(i);
        cost_queries.push(CostQuery {
            query: raptor::Query { access: all, egress: egress.to_vec(), max_rides },
            weights: w,
            access_cost: access.iter().map(reach).collect(),
            egress_cost: egress.iter().map(|e| b[TRANSIT_EGRESS_MIN] / 60.0 * e.1.get()).collect(),
        });
    }
    let slack = Duration(f64::from(ctx.parameters.boarding_slack));
    let earliest = by_rides_many(timetable, slack, &queries);
    // The cheapest search is bounded by the earliest journeys of its question, the first
    // asked for its trip: they are handed over, not searched for again.
    let known: Vec<&[Journey]> = same_question.iter().map(|&q| earliest[q].as_slice()).collect();
    let cheapest = cheapest_by_rides_many(timetable, slack, &cost_queries, &known);
    let mut by_trip = vec![Vec::new(); ctx.trip_count()];
    for (i, answer) in who.into_iter().zip(earliest).chain(who_cost.into_iter().zip(cheapest)) {
        for journey in answer {
            if !by_trip[i].contains(&journey) {
                by_trip[i].push(journey);
            }
        }
    }
    by_trip
}

/// The legs of each journey offered to trip `i`: of the journeys that ride the same runs in the
/// same order (they differ in the stop boarded or left at), only the cheapest for the
/// traveller, the first found at equal cost; of those, when there are more than
/// `max_transit_journeys`, that many, the cheapest for the traveller, ties to the first found;
/// in the order found.
fn journey_legs(
    ctx: &Context<'_>,
    times: &LinkTimes,
    i: usize,
    found: &[Journey],
) -> Vec<Vec<Leg>> {
    let access = ctx.demand.access(ctx.trip(i));
    let mut kept: Vec<(Vec<TransitRunId>, f64, Vec<Leg>)> = Vec::new();
    for journey in found {
        let walk_in =
            access.iter().find(|(s, _)| *s == journey.access.0).map_or(0.0, |w| w.1.get());
        let legs = vec![
            Leg::Walk(Duration(walk_in)),
            Leg::Journey(journey.clone()),
            Leg::Walk(journey.egress.1),
        ];
        let time = price(times, ctx.start(), ctx.departure[i], &legs, ctx.trip(i));
        let priced = Alternative { mode: Mode::Transit, legs, time, ln_path_size: 0.0, draw: 0 };
        let cost = ctx.parameters.cost(ctx.class[i], &priced.attributes());
        let runs: Vec<TransitRunId> = journey.rides.iter().map(|r| r.run).collect();
        match kept.iter_mut().find(|k| k.0 == runs) {
            Some(k) if cost < k.1 => *k = (runs, cost, priced.legs),
            Some(_) => {}
            None => kept.push((runs, cost, priced.legs)),
        }
    }
    let limit = ctx.parameters.max_transit_journeys as usize;
    if kept.len() > limit {
        let mut by_cost: Vec<usize> = (0..kept.len()).collect();
        by_cost.sort_by(|&a, &b| kept[a].1.total_cmp(&kept[b].1).then(a.cmp(&b)));
        let mut keep = vec![false; kept.len()];
        for &j in &by_cost[..limit] {
            keep[j] = true;
        }
        let mut j = 0;
        kept.retain(|_| {
            j += 1;
            keep[j - 1]
        });
    }
    kept.into_iter().map(|k| k.2).collect()
}

/// Under the limit per pair, hold the car routes the search found (`by_trip`, per trip) to
/// `max_car_routes` per origin-destination pair (`Context::car_pair`). A pair holds the distinct
/// car routes in its travellers' `sets`. A route new to its traveller's set and to the pair is
/// kept only while the pair holds fewer than the limit, the trips taken in trip order; otherwise
/// it is dropped here, so it is neither offered nor counted as found. It never replaces a route.
/// A traveller's first car route is never dropped: the limit holds back further routes, never a
/// car driver's only one, so a pair whose travellers' first routes differ (routes of equal time,
/// the tie broken one way for some departures and the other way for others) can hold more than
/// the limit. A pair is looked into only when its sets' car routes, repeats counted, and the
/// routes found exceed the limit: within the limit, every route found fits, so nothing of the
/// pair can be dropped.
fn limit_car_routes(ctx: &Context<'_>, sets: &[Vec<Alternative>], by_trip: &mut [Option<Route>]) {
    let limit = ctx.parameters.max_car_routes as usize;
    let mut bound = vec![0_usize; ctx.car_pair_trips.len()];
    for (i, set) in sets.iter().enumerate() {
        if let Some(p) = ctx.car_pair[i] {
            let held = set.iter().filter(|a| a.mode == Mode::Car).count();
            bound[p] += held + usize::from(by_trip[i].is_some());
        }
    }
    let mut dropped = Vec::new();
    let looked_into = ctx.car_pair_trips.iter().enumerate().filter(|&(p, _)| bound[p] > limit);
    for (_, trips) in looked_into {
        let mut held: HashSet<&[LinkId]> = trips
            .iter()
            .flat_map(|&i| sets[i].iter().filter(|a| a.mode == Mode::Car))
            .filter_map(Alternative::route)
            .collect();
        for &i in trips {
            let Some(route) = &by_trip[i] else { continue };
            if held.contains(&route.links[..]) {
                continue;
            }
            let first = !sets[i].iter().any(|a| a.mode == Mode::Car);
            if held.len() < limit || first {
                held.insert(&route.links[..]);
            } else {
                dropped.push(i);
            }
        }
    }
    for i in dropped {
        by_trip[i] = None;
    }
}

/// What the search offers trip `i` that its `set` does not hold, in mode order: a route's
/// three legs, or each journey's (only to a set without transit).
fn candidates(
    ctx: &Context<'_>,
    times: &LinkTimes,
    i: usize,
    set: &[Alternative],
    routes: &[(Mode, Vec<Option<Route>>)],
    journeys: &[Vec<Journey>],
) -> Vec<(Mode, Vec<Leg>)> {
    let mut out = Vec::new();
    for (mode, by_trip) in routes {
        let Some(route) = &by_trip[i] else { continue };
        if set.iter().any(|a| a.is_route(*mode, &route.links)) {
            continue;
        }
        let Some((o, d)) = ctx.ends(i, *mode) else { continue };
        let legs = vec![
            Leg::Walk(ctx.gap_walk(o.gap)),
            Leg::Route { mode: *mode, links: route.links.clone() },
            Leg::Walk(ctx.gap_walk(d.gap)),
        ];
        out.push((*mode, legs));
    }
    if !set.iter().any(|a| a.mode == Mode::Transit) {
        let legs = journey_legs(ctx, times, i, &journeys[i]);
        out.extend(legs.into_iter().map(|legs| (Mode::Transit, legs)));
    }
    out
}

/// Where a new alternative goes in a set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// At the end.
    End,
    /// In place of the alternative at this index.
    Instead(usize),
}

/// Where a new alternative of `mode` goes in `set`, of which its traveller holds the one at
/// `held`: at the end, or, for a car route when the set holds `limit` car routes (the limit per
/// traveller; `None` under the limit per pair), instead of the set's costliest car route by
/// `cost` (ties to the first in the set) other than the one held; `None` when there is none such
/// (a limit of 1 and the traveller holding its car route): the route is not offered.
fn place(
    set: &[Alternative],
    held: Option<u32>,
    mode: Mode,
    limit: Option<usize>,
    cost: impl Fn(&Alternative) -> f64,
) -> Option<Place> {
    let cars = || (0..set.len()).filter(|&j| set[j].mode == Mode::Car);
    match limit {
        Some(limit) if mode == Mode::Car && cars().count() >= limit => cars()
            .filter(|&j| held != u32::try_from(j).ok())
            .max_by(|&a, &b| cost(&set[a]).total_cmp(&cost(&set[b])).then(b.cmp(&a)))
            .map(Place::Instead),
        _ => Some(Place::End),
    }
}

/// The draw address of an alternative entering `set` with `legs`: the one it had if the set gave
/// it up before (it is then taken out of `given_up`), else one more than the largest of the set
/// and of `given_up`. So no two alternatives a traveller ever held share an address, and a route
/// that returns to the set returns with its taste.
fn draw_of(set: &[Alternative], given_up: &mut Vec<Alternative>, legs: &[Leg]) -> u32 {
    if let Some(k) = given_up.iter().position(|a| a.legs == legs) {
        return given_up.swap_remove(k).draw;
    }
    set.iter().chain(given_up.iter()).map(|a| a.draw + 1).max().unwrap_or(0)
}

/// Put `alternative` in `set` where `at` says; a car route it replaces goes to `given_up`.
fn put(
    set: &mut Vec<Alternative>,
    given_up: &mut Vec<Alternative>,
    at: Place,
    alternative: Alternative,
) {
    match at {
        Place::End => set.push(alternative),
        Place::Instead(j) => given_up.push(std::mem::replace(&mut set[j], alternative)),
    }
}

/// The saving a new alternative must bring to count as found, as a fraction of the size of the
/// cost of the cheapest alternative of its mode in the set: 0.03 is 3 %. Smaller finds still
/// enter the set; they only do not count toward the found share, which the stopping rule reads.
/// A fixed constant of the rule, not a parameter of a run.
const FIND_SAVING: f64 = 0.03;

/// Whether an alternative costing `cost` counts as found against `cheapest`, the least cost of
/// its mode in the set: always when the set holds none of its mode (`cheapest` infinite);
/// otherwise when it saves more than the fraction [`FIND_SAVING`] of that cost's size,
/// `cheapest − cost > FIND_SAVING |cheapest|`, which reads the same for a cost below zero (a
/// class's mode constant can make one negative).
fn saves_enough(cost: f64, cheapest: f64) -> bool {
    cheapest.is_infinite() || cheapest - cost > FIND_SAVING * cheapest.abs()
}

/// Add the candidates to trip `i`'s `set`, of which it holds the one at `held`, each where
/// [`place`] puts it under the limit per traveller `limit`, with its draw address
/// ([`draw_of`]); a car route replaced goes to `given_up`. Count 1 when one of those offered
/// costs, without the path-size term, enough less than every alternative of its mode the set
/// held before to count as found ([`saves_enough`]; the first of a mode counts). Every candidate
/// enters the set all the same: the saving decides only the count. A replaced route is never
/// the one held, so `held` stays its index.
#[allow(clippy::too_many_arguments, reason = "the trip's set and what the search found for it")]
fn offer(
    ctx: &Context<'_>,
    times: &LinkTimes,
    i: usize,
    set: &mut Vec<Alternative>,
    given_up: &mut Vec<Alternative>,
    held: Option<u32>,
    limit: Option<usize>,
    candidates: Vec<(Mode, Vec<Leg>)>,
) -> u64 {
    let class = ctx.class[i];
    let cost = |a: &Alternative| ctx.parameters.time_money_cost(class, &a.attributes());
    let mut cheapest = [f64::INFINITY; 4];
    for a in set.iter() {
        let of_mode = &mut cheapest[usize::from(a.mode.as_u8())];
        *of_mode = of_mode.min(cost(a));
    }
    let mut found = false;
    for (mode, legs) in candidates {
        let Some(at) = place(set, held, mode, limit, cost) else { continue };
        let time = price(times, ctx.start(), ctx.departure[i], &legs, ctx.trip(i));
        let draw = draw_of(set, given_up, &legs);
        let alternative = Alternative { mode, legs, time, ln_path_size: 0.0, draw };
        if saves_enough(cost(&alternative), cheapest[usize::from(mode.as_u8())]) {
            found = true;
        }
        put(set, given_up, at, alternative);
    }
    u64::from(found)
}

/// The search stage: every trip's set, of which it holds the alternative at `chosen`, given
/// what the search found at `times` (the car routes it gave up under the limit per traveller in
/// `given_up`), the path sizes of a set that changed rewritten over its new members (the logit's
/// choice that follows reads them; a path size depends on who is in the set, not on the
/// reading); the count of trips for which it found an alternative cheaper, without the
/// path-size term, than every alternative of its mode in their set by more than the fraction
/// [`FIND_SAVING`] of that cost ([`saves_enough`]; the first alternative of a mode counts): a
/// route that beats the routes of its mode changes what the traveller can do, whatever the
/// other modes cost.
pub(crate) fn search(
    ctx: &Context<'_>,
    times: &LinkTimes,
    sets: &mut [Vec<Alternative>],
    given_up: &mut [Vec<Alternative>],
    chosen: &[Option<u32>],
    iteration: u32,
) -> u64 {
    let mut routes: Vec<(Mode, Vec<Option<Route>>)> =
        modes_at(iteration).iter().map(|&m| (m, routes_by(ctx, times, m, sets))).collect();
    let limit = ctx.parameters.max_car_routes as usize;
    let per_traveller = match ctx.parameters.max_car_routes_per {
        CarRoutesPer::Traveller => Some(limit),
        CarRoutesPer::Pair => {
            if let Some((_, by_trip)) = routes.iter_mut().find(|(m, _)| *m == Mode::Car) {
                limit_car_routes(ctx, sets, by_trip);
            }
            None
        }
    };
    let journeys = if iteration == 0 { journeys(ctx) } else { vec![Vec::new(); ctx.trip_count()] };
    sets.par_iter_mut()
        .zip(given_up.par_iter_mut())
        .enumerate()
        .map(|(i, (set, given_up))| {
            let found = candidates(ctx, times, i, set, &routes, &journeys);
            let changed = !found.is_empty();
            let cheaper = offer(ctx, times, i, set, given_up, chosen[i], per_traveller, found);
            if changed {
                path_sizes(ctx.network, set);
            }
            cheaper
        })
        .sum()
}

#[cfg(test)]
mod tests {
    //! [`place`], [`draw_of`] and [`saves_enough`] by hand: which car route a new one replaces,
    //! which draw address an alternative gets, and which new alternative counts as found.

    use openmobisim_types::ids::{EntityId, LinkId};
    use openmobisim_types::mode::Mode;
    use openmobisim_types::units::Duration;

    use super::{Place, draw_of, place, put, saves_enough, set_out_and_told};
    use crate::alternative::{Alternative, Leg};

    /// A find counts when it saves more than 3 % of the size of the cheapest cost of its mode.
    /// By hand: from 10, a cost of 9.6 saves 4 % and 9.69 saves 3.1 %, both count; 9.71 saves
    /// 2.9 % and 9.8 saves 2 %, neither does; 10.5 is dearer. From −1 (a class's negative mode
    /// constant), −1.04 saves 4 % of 1 and counts, −1.01 saves 1 % and does not (a comparison
    /// with 0.97 times the cost would have counted it). From 0, any cheaper cost counts. Against
    /// no alternative of the mode (an infinite cost) every cost counts, the first of a mode.
    #[test]
    fn a_find_counts_when_it_saves_more_than_3_percent_of_the_cost() {
        let cases = [
            (9.6, 10.0, true),
            (9.69, 10.0, true),
            (9.71, 10.0, false),
            (9.8, 10.0, false),
            (10.5, 10.0, false),
            (-1.04, -1.0, true),
            (-1.01, -1.0, false),
            (-0.001, 0.0, true),
            (0.0, 0.0, false),
            (123.0, f64::INFINITY, true),
            (-5.0, f64::INFINITY, true),
        ];
        for (cost, cheapest, counts) in cases {
            assert_eq!(saves_enough(cost, cheapest), counts, "{cost} against {cheapest}");
        }
    }

    /// An alternative of `mode` over the link numbered `link`, its time `time` s (its cost here),
    /// with draw address `draw`.
    fn alt(mode: Mode, link: usize, time: f64, draw: u32) -> Alternative {
        let links = vec![LinkId::from_index(link)];
        let legs =
            vec![Leg::Walk(Duration(0.0)), Leg::Route { mode, links }, Leg::Walk(Duration(0.0))];
        Alternative { mode, legs, time, ln_path_size: 0.0, draw }
    }

    fn time(a: &Alternative) -> f64 {
        a.time
    }

    /// The arrival the loop tells, by hand. A trip leaves its door at 100 s, walks 20 s to its
    /// origin node and 30 s from its destination node to its door; its set holds car routes of
    /// 900 s and 700 s door to door and a bike route of 500 s. Its car search sets out from the
    /// node at 100 + 20 = 120 s and is told 100 + 700 − 30 = 770 s, and a millionth of a second:
    /// the fastest car route's arrival at the destination node, its walk to the door taken off
    /// and the walk from the door not (it is in the route's time already). The bike's would be
    /// told 100 + 500 − 30 = 570 s. A set without a car route tells the car nothing, and so does
    /// an empty set (iteration 0).
    #[test]
    fn the_told_arrival_is_the_fastest_held_routes_arrival_at_the_destination_node() {
        let set = [
            alt(Mode::Car, 0, 900.0, 0),
            alt(Mode::Bike, 1, 500.0, 1),
            alt(Mode::Car, 2, 700.0, 2),
        ];
        let (departure, car) = set_out_and_told(100.0, &set, Mode::Car, (20.0, 30.0));
        assert!((departure.get() - 120.0).abs() < 1e-9, "sets out at {} s", departure.get());
        let car = car.expect("a car route is held").get();
        assert!((car - 770.000_001).abs() < 1e-9, "the car told {car} s");
        let bike = set_out_and_told(100.0, &set, Mode::Bike, (20.0, 30.0)).1.expect("held").get();
        assert!((bike - 570.000_001).abs() < 1e-9, "the bike told {bike} s");
        assert_eq!(set_out_and_told(100.0, &set[1..2], Mode::Car, (20.0, 30.0)).1, None);
        assert_eq!(set_out_and_told(100.0, &[], Mode::Car, (20.0, 30.0)).1, None);
    }

    #[test]
    fn a_new_car_route_replaces_the_costliest_car_route_not_held_ties_to_the_first() {
        // Car routes of 100 s, 300 s and 200 s, a bike between them; a limit of 3.
        let set = [
            alt(Mode::Car, 0, 100.0, 0),
            alt(Mode::Bike, 1, 50.0, 1),
            alt(Mode::Car, 2, 300.0, 2),
            alt(Mode::Car, 3, 200.0, 3),
        ];
        let at = |held, limit| place(&set, held, Mode::Car, limit, time);
        assert_eq!(at(Some(0), Some(3)), Some(Place::Instead(2)), "the 300 s route");
        assert_eq!(at(Some(2), Some(3)), Some(Place::Instead(3)), "held: the 200 s route");
        assert_eq!(at(Some(1), Some(3)), Some(Place::Instead(2)), "the bike held");
        assert_eq!(at(None, Some(3)), Some(Place::Instead(2)), "nothing held");
        assert_eq!(at(Some(0), Some(4)), Some(Place::End), "below the limit");
        assert_eq!(at(Some(0), None), Some(Place::End), "the limit per pair");
        assert_eq!(place(&set, Some(0), Mode::Bike, Some(1), time), Some(Place::End), "a bike");
        let tie =
            [alt(Mode::Car, 0, 100.0, 0), alt(Mode::Car, 2, 300.0, 1), alt(Mode::Car, 3, 300.0, 2)];
        assert_eq!(
            place(&tie, Some(0), Mode::Car, Some(3), time),
            Some(Place::Instead(1)),
            "a tie"
        );
        let one = [alt(Mode::Car, 0, 100.0, 0)];
        assert_eq!(place(&one, Some(0), Mode::Car, Some(1), time), None, "1, the route held");
        assert_eq!(
            place(&one, None, Mode::Car, Some(1), time),
            Some(Place::Instead(0)),
            "1, none held"
        );
    }

    #[test]
    fn a_new_alternative_takes_an_address_never_held_and_a_returning_route_its_own() {
        // Addresses 0, 1 and 2 held; the route at 2 given up for a fourth, then a fifth arrives,
        // then the route given up returns.
        let mut set = vec![
            alt(Mode::Car, 0, 100.0, 0),
            alt(Mode::Bike, 1, 50.0, 1),
            alt(Mode::Car, 2, 300.0, 2),
        ];
        let mut given_up = Vec::new();
        let fourth = alt(Mode::Car, 4, 90.0, 0);
        let draw = draw_of(&set, &mut given_up, &fourth.legs);
        assert_eq!(draw, 3, "one more than the largest held");
        put(&mut set, &mut given_up, Place::Instead(2), Alternative { draw, ..fourth });
        assert_eq!(given_up.len(), 1, "the route replaced given up");
        let fifth = alt(Mode::Car, 5, 80.0, 0);
        assert_eq!(draw_of(&set, &mut given_up, &fifth.legs), 4, "not 3, the fourth's");
        let returning = alt(Mode::Car, 2, 70.0, 0);
        assert_eq!(draw_of(&set, &mut given_up, &returning.legs), 2, "its own");
        assert!(given_up.is_empty(), "taken out of the routes given up");
    }
}
