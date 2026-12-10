# Run time

% src: crates/loop/README.md (the five stages); crates/io-parquet/README.md (`iterations.parquet`: the stage seconds);
% measurements of the five published cases

How long a run takes depends on the size of the network, the number of travellers and the number of iterations. This
page says what the time is made of, gives the run times of the five published cases, and shows what the number of
threads changes.

**The machine behind every time on this page**: a 2023 laptop with an Apple M2 Pro processor (12 cores) and 32 GB of
memory. The times are wall-clock times; the same run takes another time on another machine. Times are in no result
but the stage seconds of the iterations table, and never in a fingerprint.

## What a run's time is made of

% src: crates/loop/README.md ("Search", "Choose", "Load", "Measure", "Assess"); crates/summary/README.md ("Tiles",
% "Computation time"); run by the writer on the Delft run

A call of `run_file` reads the inputs, iterates, and writes the files. Each iteration has five stages, and the
iterations table gives the seconds of each, per iteration:

| Column | Stage | What it does |
|---|---|---|
| `search_s` | search | finds routes: for cars at every iteration, on the travel times of the last loading; for bikes, walkers and public transport at the first iteration only, since their times never change |
| `choose_s` | choose | each traveller offered a new choice takes one alternative of its set; under the logit, each one not offered is asked which it would take (the share who would change) |
| `load_s` | load | moves every car, bike and walker along its route, link by link |
| `measure_s` | measure | prices every car route of every set again on the new travel times |
| `assess_s` | assess | computes the iteration's row: the mean, the counts, the shares |

The tables are Parquet files; reading them in Python needs a Parquet reader, for instance pandas with pyarrow
(`pip install pandas pyarrow`): see [Reading the results](results.md).

```python
import pyarrow.compute as pc
import pyarrow.parquet as pq

iterations = pq.read_table("delft-run/iterations.parquet")
for stage in ("search_s", "choose_s", "load_s", "measure_s", "assess_s"):
    first = iterations[stage][0].as_py()
    total = pc.sum(iterations[stage]).as_py()
    print(f"{stage:10} {first:5.2f} s at iteration 0, {total:5.2f} s over the {iterations.num_rows} iterations")
```

```text
search_s    0.47 s at iteration 0,  1.09 s over the 9 iterations
choose_s    0.00 s at iteration 0,  0.04 s over the 9 iterations
load_s      0.08 s at iteration 0,  0.88 s over the 9 iterations
measure_s   0.02 s at iteration 0,  0.31 s over the 9 iterations
assess_s    0.00 s at iteration 0,  0.01 s over the 9 iterations
```

In this run of Delft the search takes the most time, then the loading. The summary page shows the same five sums
under "Computation time", and its tile "run time" is their total; reading the inputs and writing the files are not in
it.

## The five cases

% src: measurements of `run_file` on each published case (doi:10.5281/zenodo.24585967), one fresh process per run, on
% the machine above

Each row is one call of `run_file` on the case as published. The run time is the wall-clock time of the whole call,
reading the inputs and writing the files included.

| Case | Travellers | Links, all modes | Iterations | Run time (s) | Search at iteration 0 (s) | Search, later iterations together (s) | Load, all iterations (s) | Measure, all iterations (s) | Peak memory (GB) |
|---|---|---|---|---|---|---|---|---|---|
| `dotnet` | 39 919 | 408 | 22 | 1.0 | 0.1 | 0.3 | 0.3 | 0.1 | 0.24 |
| `delft` | 37 649 | 88 512 | 9 | 2.9 | 0.5 | 0.6 | 0.9 | 0.3 | 1.03 |
| `lyon` | 117 073 | 413 832 | 10 | 39.0 | 18.4 | 9.6 | 5.3 | 2.0 | 4.98 |
| `amsterdam` | 198 252 | 489 167 | 9 | 47.1 | 22.7 | 9.6 | 7.4 | 3.0 | 4.94 |
| `paris` | 243 203 | 520 684 | 6 | 79.5 | 60.9 | 4.2 | 3.5 | 0.9 | 8.99 |

Each value is the median of three runs. Two runs of one case can differ by up to about three seconds (Lyon: 38.1 to
41.4 s) and, in peak memory, by up to about 1 GB (Paris: 8.42 to 9.37 GB), with the same results to the byte: the
machine's other work changes the time and the memory, not the run.

What these five rows show:

- **Run time and memory rise with the size of the case.** The five cases are in the same order by links and by run
  time, and by peak memory but for Lyon and Amsterdam, which both peak near 5 GB (Lyon from 4.37 to 5.05 GB over its
  three runs). The largest, Paris, used about 9 GB of memory, more than the memory of a machine with 8 GB.
- **The first search is the largest single part in the three large cities**: 47 % of Lyon's run time, 48 % of
  Amsterdam's and 77 % of Paris's. It is the one search that covers bikes, walkers and public transport as well as
  cars. Paris has the most walk links of the five (426 740) and the most travellers.
- **Each further iteration costs a car search, a loading and a measure.** In Lyon the nine later iterations took
  9.6 s of search, about 1.1 s each; in Paris the five later iterations took 4.2 s, about 0.8 s each. Paris also has
  the fewest cars: 25.7 % of its travellers drive, against 57.3 % in Lyon ([The cases](cases.md)).
- **The number of travellers alone does not set the time**: `dotnet` has more travellers than Delft and runs in a
  third of the time, on a network of 408 links against 88 512.

Five cases cannot separate the effect of the links from that of the travellers, the modes or the timetable: the cases
differ in all of them at once. For a case of your own, the stage seconds of a short trial run
(`iteration_cap` set to 2 or 3, [The settings file](settings.md)) show what one iteration costs.

## Iterations

% src: crates/loop/README.md ("Stop"); PARAMETERS.md (`iteration_cap`, `iteration_floor`)

A run iterates until its stopping rule holds, and at most `iteration_cap` times (50 by default). The five cases stop
by the rule after 6 to 22 iterations; a run the rule does not stop runs to the cap. Lowering the cap shortens a run
and can leave it less settled: the iterations table says by how much ([The settings file](settings.md) shows a run
capped at 5 iterations, [The iteration](../concepts/iteration.md) the rule).

## Threads

% src: crates/binding/README.md ("Meanings and assumptions": `RAYON_NUM_THREADS`); crates/loop/README.md
% ("Determinism"); measured on Delft, the median of six runs per row

A run uses the machine's processor threads; the environment variable `RAYON_NUM_THREADS`, set before Python starts,
sets how many ([Running a run again](reproducibility.md)). The results are the same at any number. For Delft:

| Threads | Run time (s) | Search, all iterations (s) | Load, all iterations (s) | Measure, all iterations (s) |
|---|---|---|---|---|
| 1 | 11.6 | 7.7 | 0.9 | 2.0 |
| 2 | 6.9 | 4.1 | 0.9 | 1.1 |
| 4 | 4.3 | 2.1 | 0.9 | 0.6 |
| 8 | 3.1 | 1.2 | 0.9 | 0.3 |
| 12 | 2.9 | 1.1 | 0.9 | 0.3 |

Each value is the median of six runs. Two runs at the same setting can differ: at 4 threads Delft took from 4.3 s to
6.2 s; at 12 threads, the default on this machine, from 2.8 to 3.0 s, as in the table of the five cases (2.9 s). The
search and the measure take less time with more threads; the loading takes the same time at every count. From 8 to 12
threads little changes on this machine, whose 12 cores are 8 fast and 4 slower ones.

## The car search's bound

% src: crates/loop/README.md ("Search"); crates/search/README.md ("Meanings and assumptions"); PARAMETERS.md
% (`bound_links`, `bound_bin`)

On a congested network the car searches of the later iterations take much of a run's time. Each search is guided by a
bound on the rest of the traveller's way that knows the links of the last loading with the most car delay: `bound_links`
of them (30 by default), each with the least time a car could take on it, kept in time bins of `bound_bin` seconds
(20 by default) ([Routes and route sets](../concepts/search.md#the-fastest-route)). More links let the search look at
fewer streets, but each costs it some work at every street it looks at; a narrower bin gives a closer bound and costs
the search more bins to read. Measured on one laptop (medians of three runs, the two searches alternating while other
work ran on the machine, so these times compare with each other and not with the table of the five cases): on Delft's
published case at 1.75 times
its trips, run to the stopping rule (22 iterations), the car search took 0.54 s per iteration at the defaults against
1.06 s with release 0.2.1's free-flow bound, and the run 21 s against 32 s; on Amsterdam's published case (9
iterations) 1.45 s against 2.32 s, and the run 54 s against 61 s, the first iteration, which searches bikes, walkers
and public transport as well, unchanged. 10 links did as well as 30 on Delft's published case and far less well at
1.75 times its trips, 100 links less well in every case; bins of 5 and 60 s did as well as 20 s. On the small
synthetic city `dotnet` (408 links) the bound costs more than it saves: its car searches after the first iteration
took 0.31 s in all against 0.22 s at `bound_links = 0`, and the run 1.10 s against 0.99 s. Each link the bound knows also costs, once per iteration, one search over the whole
network and 8 bytes of memory per node, and one step of the bound grows with the cube of their number. Neither
setting changes a result: at any setting a run writes the same trips, links and routes tables, so both can be tried on
a short trial run (`iteration_cap` set to 3, say) by comparing `search_s` in the iterations table. `bound_links = 0`
leaves the search the free-flow bound.

## For bikes

% src: crates/loop/README.md ("Search": bikes, walkers and transit at iteration 0 only); crates/search/README.md
% ("Bikes")

Bike routes are searched once, at the first iteration: a bike's time on a link never changes, so its shortest route
does not either. Cyclists add to the first search and to every loading, where each is moved along its route and
counted per link and bin, and to nothing else: they are not searched or priced again at later iterations.

## See also

- [The iteration](../concepts/iteration.md): the five stages and the stopping rule.
- [The cases (reference)](../reference/cases.md): the cases' sizes.
