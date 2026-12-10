# openmobisim-search

The fastest route per mode at the current link times: the route of earliest arrival from one
node to another, setting out at a given second, each link's time read from the last loading
at the instant the route enters it; and its tree form, every node within a bound of one node. Depends on `openmobisim-types`, `openmobisim-graph`,
`openmobisim-loading` and `rayon`, nothing else.

## Inputs
- The `Network` (`openmobisim-graph`): per link its upstream and downstream node, length,
  free-flow time per mode and modes allowed; per node the links leaving it and entering it.
- The link times, `LinkTimes` (`openmobisim-loading`), the reading of a loading on that
  network; an empty loading reads free flow everywhere.
- A `Query` per route wanted: origin node, destination node, mode (car, bike or walk),
  departure (seconds since the window's start: any instant, not only a whole second), the
  traveller's trip, or none for a traveller the loading did not have, and a known arrival
  (`known`), or none: an arrival at the destination the traveller can make, in seconds since the
  window's start (the loop tells a car the arrival of the fastest car route its set holds,
  walked on these link times, and a millionth of a second).
- The worst links of the reading, `LinkTimes::worst` (`LinkTimes::with_worst(count, bin)`, in
  `openmobisim-loading`), the links of the loading with the most car delay, each with its least
  time per bin of entry instants (`LinkTimes::least`); none for a reading made without them.

## Outputs
- `Search::new(&network, &times)` is the search with its scratch, reusable across queries.
  `Search::over(&network, &times, &worst)` is the same with `worst = Worst::new(&network,
  &times)`, the worst links of the reading and the free-flow times around them, for a car's
  bound when it is told a known arrival (in debug builds it panics if `worst` was made from
  other link times). Each worst link costs one backward search over the network per table of
  link times and 8 bytes per node, and the step that joins them (Floyd and Warshall's) grows
  with the cube of their count.
  `Search::fastest(&query)` returns `Option<Route>`: `None` when the destination cannot be
  reached on links the mode may use; the empty route arriving at the departure when the origin
  is the destination; otherwise the route of earliest arrival, but for the known limit at a
  tie (below).
- `Route { links, arrival }`: the links in the order travelled, and the arrival at the
  destination in seconds since the window's start.
- `Search::reach(origin, mode, departure, bound)` returns `Vec<(NodeId, Duration)>`: every
  node the mode reaches from the origin within `bound` seconds of the departure, with its
  earliest arrival in seconds since the window's start (as `Route::arrival`; but for the known
  limit at a tie, below), sorted by node id; the origin is among them, at the departure.
- `Search::reach_backward(destination, mode, bound)`, bike and walk only: every node from
  which the mode reaches the destination within `bound` seconds, with that time in seconds,
  sorted by node id; the destination is among them, at 0.
- `fastest_many(&network, &times, &queries)` answers every query in parallel (rayon, one
  search per thread, each `Search::over` the worst links of `times`, made once); answer `i` is
  query `i`'s, the same bit for bit at any thread count. The queries are taken in the order of
  mode and destination, so that a thread keeps one bound (below) for the queries to one
  destination. The routes are `fastest`'s, query by query.

## Units
Seconds and metres. The departure and the arrival are `f64` seconds since the window's start
(a `Duration`), never rounded, on the clock of `LinkTimes::exit`.

## Meanings and assumptions
- A route's time is walked link by link: each link entered when the one before it ends, its
  exit `LinkTimes::exit(link, mode, t, reader)` at that entry `t` for the query's traveller,
  the reader carried from link to link (the recorded car whose place the traveller took).
  Nothing else costs time: no turn, no node delay, no waiting at a node (on first-in-first-out
  times waiting never helps). The arrival is `LinkTimes::route_time` of the route added to the
  departure, to the bit. A traveller's own car in the last loading is not in its way.
- Fastest means earliest arrival. The search is label-setting Dijkstra over nodes on the
  arrival, one label per node, exact on link times that are first-in-first-out and depend on the
  instant of entry alone (Kaufman and Smith 1993). The reading is first-in-first-out by
  construction, and depends besides on the recorded car whose place the traveller took on the
  link before. So the search guarantees the earliest arrival over every path where no two routes
  reach a node at exactly the same instant having taken different places there (one a recorded
  car's and the other none, or two different cars'); at such a tie it can miss it (Ties, below).
  The arrival it returns is always the reading's walk of its route. It is goal-directed (A\*,
  Hart, Nilsson and Raphael 1968) by a lower bound on the rest of the way: the mode's free-flow
  time from the node to the destination, shrunk by one part in a million against rounding. It
  holds because no link time is below free flow (checked in debug builds); it changes how much
  is explored, never the route. The bound is a search backward from the destination on free-flow
  times, run on only as far as the queries to that destination ask (a time is final once no time
  still queued is below it): the nodes their routes come near, not the whole network. A `Search`
  keeps the bound of the destination and mode it last served.
- A known arrival changes no answer. Told one, the search drops every label whose key (its
  arrival plus the bound on the rest of the way) is after it, since no route through it arrives
  by then; if the destination is not reached by it, the search is run again untold. A car's
  bound, told a known arrival by a `Search::over`, counts each worst link at the least time it
  gave (`LinkTimes::least`) over the instants a label the search keeps can enter it, and every
  other link at its free-flow time: from a node, the shortest time to the destination over those
  times. The instants run from the departure plus the free-flow time from the origin to the
  link, to the known arrival less the link's least time over them and the bound from its
  downstream end (the end narrowed by whole bins until that holds), widened by a millionth of a second at
  both ends; a link left no instant is left out. The links are taken
  in the order of the bound from their downstream ends (Dijkstra over the worst links), so each is final
  when its instants are set. That bound is a shortest time over times never above those the
  search reads on a label it keeps, so the key does not fall along any link such a label crosses,
  and every node the search settles carries the label plain Dijkstra gives it: the same route,
  link for link. Its part without the worst links is the destination's backward search over the
  network without them, run on only as far as it is asked; from a worst link's downstream end it is
  sought no further than the known arrival allows, since a longer time leaves the link no
  instant. A worst link's part is its least time and a table of the free-flow times from every
  node to it. Untold, every least time is the free-flow time, and the bound is the
  free-flow time to the destination. With no worst link the bound is the free-flow time, and
  the known arrival alone drops what cannot arrive by it.
- The tree form is the same label-setting over the same scratch and tie rule, without the
  goal (plain Dijkstra), stopped when the least label is more than the bound after the
  departure: a node is in when its arrival less the departure is at most the bound. `reach`'s
  arrival at a node is the one `fastest` finds to it. `reach_backward` is the bound's search
  run to a limit, over the links entering each node on free-flow times, which is exact for a
  bike and a walker only (their
  times do not depend on the instant); a car's backward search would need its arrival.
- Ties: two routes reaching a node at exactly the same instant are decided by the shorter in
  metres, then fewer links, then the lower id of the link arriving at the node. The search's
  known limit: the tie rule does not look at the recorded car whose place each route took on
  the link into the node. The route it keeps can leave the next link one headway of that link
  later than the route it drops would, and the queues on later links can add to that
  difference (one headway is not a bound on the difference in arrival); the route returned is
  then not the earliest (`tests/fastest.rs`, by hand: two
  links of 72 s into one node, both left at 75 s, one in a recorded car's place; the other,
  the shorter in metres, is kept, and its route arrives at 152 s where the dropped one arrives
  at 148 s, both as the loading run again with the traveller on each).
- Links that forbid the mode are never taken.

## Errors
Nothing is refused by a return value: an unreachable destination is `None`. `fastest` and
`reach` panic, as the reading does, for transit (it runs on its timetable, not on links), and
for a node the network does not have; `reach_backward` panics for car and transit. In debug builds it panics if a link time read is below the link's
free-flow time (the reading would be broken).

## Bikes
A bike's or a walker's bound never counts a worst link (the worst links hold car delay; a bike
reads none): their bound is the free-flow time, which is their exact time. The search accepts a
known arrival for any mode; the loop never tells a bike or a walker one (they are searched at
iteration 0 only, on empty sets). A told bike over a worst link is tested by hand (below).
A bike and a walker cross each link in its length over their mode's speed (the graph's
`bike_speed` and `walk_speed`), at every instant, whatever the cars do: their fastest route is
their shortest by length, from any departure, and its arrival is the departure plus the
route's length over the speed. A bike rides every link its mode set allows, a cycle path
included; a street with a car queue costs it nothing more. Test 9 checks these routes against
networkx's shortest paths by length. A bike's `reach` reads no queue either: its tree is its
tree at free flow, judged against networkx's bounded Dijkstra (`tests/reach.rs`); the trees on
loaded times (`tests/brute_force.rs`) are by car. A bike's or a walker's `reach_backward` is the time to a
node from every node around it, on the links its mode may use in their own direction: a
one-way cycle path is ridden one way only, backward as forward.

## Tests
`cargo test -p openmobisim-search`. Each expected value comes from outside the crate: test 9,
bike, walk and free-flow car routes equal to networkx's shortest paths by length on a jittered
12 × 12 grid (`tests/networkx_routes.py` writes the fixture; networkx 3.7; arrivals within
1e-9 of length over speed); the tree form against networkx's `single_source_dijkstra` with a
cutoff on a jittered 10 × 10 grid with 30 links closed to walkers (`networkx_routes.py reach`
writes the fixture: 8 origins, forward on foot within 450 m and by bike within 600 m, and on
foot on the reversed graph; the same nodes, their times within 1e-9 of length over speed;
forward and backward differ for at least 3 origins); `reach` by car on the five loaded nodes
below against every simple path (2 000 trees within 120.02 s, which cuts nodes off, and within
300.02 s, which reaches over best paths of two links or more: a node is reached exactly when
the best path arrives within the bound, at that arrival); the bound by hand (a car at
50 km/h crosses 100 m in 7.2 s: within 7.2 s a node and its four neighbours, within 7.1 s the
node alone); car backward and transit refused; a free-flow car detour by hand on a 5 × 5 grid with two slow links
(43.2 s against 50.4 s, the route among four of equal time fixed by the tie rule by hand, the
bike direct in 96 s); two routes of two links arriving at the same instant by car, bike and on
foot (21.6, 72 and 225 s by hand), the one whose last link has the lower id taken whichever the
search finds first; the known limit at a tie (the route kept arriving at 152 s, the one dropped
at 148 s, by hand and against the loading run again); the switch between a queued short link and
a free long route by Vickrey's bottleneck (72 + t/2 against 144 s: short at departures 0 and
100, long at 300, arrivals 72, 222 and 444 s by hand and equal to the reading's walk to the
bit); an empty route at the origin, a link forbidding cars, transit refused; a brute force on
five fully linked nodes with queues (200 queries, the arrival equal to the best of every simple
path walked on the reading, over 41 loadings, each query asked at five settings of the worst links
(none; 3, 6 and 30 links; bins of 5 to 300 s), untold and told the arrival of every simple path
and its own departure, every answer the same route). The known arrival and the worst links
against another method (`tests/plain_dijkstra_on_congested_grids.rs`): on a 30 × 30 grid loaded
with 30 000 cars, its weak links spread over the grid, and on the same grid with two rivers of
weak links, every answer at five settings (none; 10, 30 and 100 links; bins of 5 to 300 s), told
seven arrivals (its own, later, that of a held route, and two that nothing reaches) and untold,
is the route of a plain label-setting search written in the test, link for link, arriving at its
instant to the bit (150 queries per grid in a debug build, 1 500 in release, which CI runs too). A
property of the floors (`tests/no_reading_below_its_floor.rs`): on the same two grids no reading,
whoever reads, is below the least time of the bin it enters in, at 30, 100 and every delayed
link, in bins of 5, 20, 60 and 300 s (2 000 walks per grid in a debug build, 20 000 in release,
which CI runs too). By hand (`tests/told_search_finds_the_fastest_route_by_hand.rs`), a search
told a slower route's arrival, first to its destination, finds the fastest route, at several
settings and untold too: over a worst link whose downstream end is 288 s from the destination,
more than half the 360 s the known arrival leaves (416.8 s against 460 s); round a worst link
whose floor is 252 s in every bin, by a way 144 s long whose last node but one is 133.2 s from
the destination (258.4 s against 392 s over the link and 280 s direct); over a worst link whose
floor falls from 232 s in the window's first bin to the free-flow 72 s in a later one (372 s
against 424 s); over three worst links in a row (200.8 s against 352 s); and a bike by a cycle
path over a worst link, told and untold (580 s).
`fastest_many` answers six queries of mixed modes and destinations each in its place, by the
same hand derivations, as a batch and each as a batch of one, and no query with no answer; its
determinism over 1 and 8 threads and two runs is tested with the whole chain, by car, bike and
walk on loaded readings (`crates/loop/tests/determinism.rs`). The run time
on the 100 × 100 grid is reported by hand: `cargo test --release -p openmobisim-search --test
run_time -- --ignored --nocapture`.
