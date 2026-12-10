//! The worst links of a reading by hand (`LinkTimes::with_worst`): the links of most car delay,
//! most delay first, none that a car crossed twice.
//!
//! Every link here is one lane at 50 km/h, 100 m long (7.2 s), 360 veh/h (a headway of 10 s)
//! unless said. `k` cars entering one such link at 0 s leave at 7.2, 17.2, ..., 7.2 + 10 (k − 1)
//! s: a delay of 10 (0 + 1 + ... + (k − 1)) = 5 k (k − 1) s in all.
//!
//! For bikes: a bike's crossing is no car's; the worst links are chosen by car delay alone.

mod common;

use common::{VALUES, at, car_link, line, link, vehicle, window};
use openmobisim_graph::network::NetworkBuilder;
use openmobisim_loading::link_times::LinkTimes;
use openmobisim_loading::point_queue::load;
use openmobisim_types::ids::{EntityId, LinkId};
use openmobisim_types::mode::Mode;

/// Three links in a line, `l0`, `l1` and `l2`, with 2, 4 and 3 cars entering each at 0 s: car
/// delays of 10, 60 and 30 s by hand. The worst links are `l1`, `l2`, `l0` in that order; at
/// most two, `l1` and `l2`; at most none, none.
#[test]
fn the_worst_links_come_most_delay_first() {
    let net = line(&[car_link(100.0, 360.0); 3]);
    let mut cars = Vec::new();
    for (l, count) in [(0, 2), (1, 4), (2, 3)] {
        for _ in 0..count {
            let trip = u32::try_from(cars.len()).expect("few cars");
            cars.push(vehicle(trip, Mode::Car, &[link(l)], 0));
        }
    }
    let loading = load(&net, &cars, window(300, 3_600)).expect("the cars load");
    let times = LinkTimes::new(&net, &loading.links);
    assert_eq!(times.worst(), &[] as &[LinkId], "a reading made without them has none");
    let worst = |count| times.clone().with_worst(count, 20).worst().to_vec();
    assert_eq!(worst(30), vec![link(1), link(2), link(0)], "most delay first");
    assert_eq!(worst(2), vec![link(1), link(2)], "the two of most delay");
    assert_eq!(worst(0), Vec::<LinkId>::new(), "none");
}

/// A link a car crossed twice is not a worst link, however much delay it holds. Link `u` from
/// A to B and `v` back from B to A (1 800 veh/h: no queue); `z` from C to D. Car 0 drives u, v
/// and u again from 0 s; cars 1, 2 and 3 drive u alone from 0 s; cars 4 and 5 drive z from 0 s.
/// On u the four cars entering at 0 s leave at 7.2, 17.2, 27.2 and 37.2 s; car 0 is back at A at
/// 14.4 s and, behind cars 1 to 3, leaves u again at 37.2 + 10 = 47.2 s, 25.6 s late: u holds
/// 10 + 20 + 30 + 25.6 = 85.6 s of car delay, z 10 s. The worst links are z alone.
#[test]
fn a_link_a_car_crossed_twice_is_not_a_worst_link() {
    let mut b = NetworkBuilder::new();
    for (name, x) in [("A", 0.0), ("B", 100.0), ("C", 0.0), ("D", 100.0)] {
        b.add_node(name, at(x, if name < "C" { 0.0 } else { 500.0 }));
    }
    b.add_link("u", "A", "B", car_link(100.0, 360.0));
    b.add_link("v", "B", "A", car_link(100.0, 1_800.0));
    b.add_link("z", "C", "D", car_link(100.0, 360.0));
    let net = b.build(VALUES).expect("the network builds");
    let id = |name: &str| net.link_ids().typed_id_of(name).expect("a link");
    let (u, v, z) = (id("u"), id("v"), id("z"));
    let mut cars = vec![vehicle(0, Mode::Car, &[u, v, u], 0)];
    cars.extend((1..=3).map(|trip| vehicle(trip, Mode::Car, &[u], 0)));
    cars.extend((4..=5).map(|trip| vehicle(trip, Mode::Car, &[z], 0)));
    let loading = load(&net, &cars, window(300, 3_600)).expect("the cars load");
    // The premise, from the record: u holds 85.6 s of car delay, z 10 s.
    let (start, entry, exit, _) = loading.links.crossings();
    let delay = |l: LinkId| {
        let k = start[l.index()] as usize..start[l.index() + 1] as usize;
        k.map(|k| exit[k] - entry[k] - 7.2).sum::<f64>()
    };
    assert!((delay(u) - 85.6).abs() < 1e-9, "u holds {} s", delay(u));
    assert!((delay(z) - 10.0).abs() < 1e-9, "z holds {} s", delay(z));
    let times = LinkTimes::new(&net, &loading.links).with_worst(30, 20);
    assert_eq!(times.worst(), &[z], "z alone");
}
