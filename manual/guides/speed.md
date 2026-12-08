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
search_s    0.49 s at iteration 0,  1.83 s over the 12 iterations
choose_s    0.00 s at iteration 0,  0.05 s over the 12 iterations
load_s      0.08 s at iteration 0,  1.18 s over the 12 iterations
measure_s   0.02 s at iteration 0,  0.39 s over the 12 iterations
assess_s    0.00 s at iteration 0,  0.01 s over the 12 iterations
```

In this run of Delft the search takes most of the time, then the loading. The summary page shows the same five sums
under "Computation time", and its tile "run time" is their total; reading the inputs and writing the files are not in
it.

## The five cases

% src: measurements of `run_file` on each published case (doi:10.5281/zenodo.24585967), one fresh process per run, on
% the machine above

Each row is one call of `run_file` on the case as published. The run time is the wall-clock time of the whole call,
reading the inputs and writing the files included.

| Case | Travellers | Links, all modes | Iterations | Run time (s) | Search at iteration 0 (s) | Search, later iterations together (s) | Load, all iterations (s) | Measure, all iterations (s) | Peak memory (GB) |
|---|---|---|---|---|---|---|---|---|---|
| `dotnet` | 39 919 | 408 | 35 | 1.3 | 0.1 | 0.3 | 0.4 | 0.1 | 0.24 |
| `delft` | 37 649 | 88 512 | 12 | 4.1 | 0.5 | 1.3 | 1.2 | 0.4 | 1.15 |
| `lyon` | 117 073 | 413 832 | 15 | 51.4 | 19.3 | 17.2 | 8.1 | 3.3 | 4.48 |
| `amsterdam` | 198 252 | 489 167 | 12 | 63.5 | 22.9 | 21.5 | 10.0 | 4.1 | 4.91 |
| `paris` | 243 203 | 520 684 | 6 | 83.2 | 64.1 | 4.7 | 3.6 | 1.0 | 8.31 |

Each value is the median of three runs. Two runs of one case can differ by up to about ten seconds (Paris: 78.7 to
88.3 s) and, in peak memory, by up to about 1.5 GB (Lyon: 3.55 to 4.97 GB).

What these five rows show:

- **Run time and memory rise with the size of the case.** The five cases are in the same order by links, by run time
  and by peak memory. The largest, Paris, used 8.3 GB of memory, more than the memory of a machine with 8 GB.
- **The first search is the largest single part in the three large cities**: 38 % of Lyon's run time, 36 % of
  Amsterdam's and 77 % of Paris's. It is the one search that covers bikes, walkers and public transport as well as
  cars. Paris has the most walk links of the five (426 740) and the most travellers.
- **Each further iteration costs a car search, a loading and a measure.** In Lyon the fourteen later iterations took
  17.2 s of search, about 1.2 s each; in Paris the five later iterations took 4.7 s, about 0.9 s each. Paris also has
  the fewest cars: 25.7 % of its travellers drive, against 57.3 % in Lyon ([The cases](cases.md)).
- **The number of travellers alone does not set the time**: `dotnet` has more travellers than Delft and runs in a
  third of the time, on a network of 408 links against 88 512.

Five cases cannot separate the effect of the links from that of the travellers, the modes or the timetable: the cases
differ in all of them at once. For a case of your own, the stage seconds of a short trial run
(`iteration_cap` set to 2 or 3, [The settings file](settings.md)) show what one iteration costs.

## Iterations

% src: crates/loop/README.md ("Stop"); PARAMETERS.md (`iteration_cap`, `iteration_floor`)

A run iterates until its stopping rule holds, and at most `iteration_cap` times (50 by default). The five cases stop
by the rule after 6 to 35 iterations; a run the rule does not stop runs to the cap. Lowering the cap shortens a run
and can leave it less settled: the iterations table says by how much ([The settings file](settings.md) shows a run
capped at 5 iterations, [The iteration](../concepts/iteration.md) the rule).

## Threads

% src: crates/binding/README.md ("Meanings and assumptions": `RAYON_NUM_THREADS`); crates/loop/README.md
% ("Determinism"); measured on Delft, the median of three runs per row

A run uses the machine's processor threads; the environment variable `RAYON_NUM_THREADS`, set before Python starts,
sets how many ([Running a run again](reproducibility.md)). The results are the same at any number. For Delft:

| Threads | Run time (s) | Search, all iterations (s) | Load, all iterations (s) | Measure, all iterations (s) |
|---|---|---|---|---|
| 1 | 20.2 | 14.7 | 1.2 | 3.1 |
| 2 | 11.3 | 7.6 | 1.2 | 1.6 |
| 4 | 6.9 | 3.9 | 1.2 | 0.9 |
| 8 | 4.9 | 2.4 | 1.2 | 0.5 |
| 12 | 4.6 | 2.1 | 1.3 | 0.5 |

Two runs at the same setting can differ: at 12 threads, the default on this machine, Delft took 4.6 s here and 4.1 s
in the table of the five cases. The search and the measure take less time with more threads; the loading takes the
same time at every count. From 8 to 12 threads little changes on this machine, whose 12 cores are 8 fast and 4 slower
ones.

## For bikes

% src: crates/loop/README.md ("Search": bikes, walkers and transit at iteration 0 only); crates/search/README.md
% ("Bikes")

Bike routes are searched once, at the first iteration: a bike's time on a link never changes, so its shortest route
does not either. Cyclists add to the first search and to every loading, where each is moved along its route and
counted per link and bin, and to nothing else: they are not searched or priced again at later iterations.

## See also

- [The iteration](../concepts/iteration.md): the five stages and the stopping rule.
- [The cases (reference)](../reference/cases.md): the cases' sizes.
