# Steering Center performance controls

The [browser fixture](browser-fixture.json) fixes the limits before live mapping work. Run the same workload with the viewer absent and present. Keep the one-shot CLI baseline separate from the matched long-lived control. A fresh process pays for startup and verification on every invocation.

## Linux CLI reference

The staged v0.6.0-rc1 executable had SHA-256 `12c51d1faee77993591a24f60f0af980842d4fda918a1c2f9d0e3f8c2517dc88`. The host had a Ryzen 7 5700U, 16 logical processors and 14 GiB usable RAM. Set `PROJECTATLAS_NO_TELEMETRY=1`. Use a blank directory for the small case and a separate clean checkout of VS Code at `1b6a188127eeaf9194f945eb6eb89a657e93c54c` for the large case (16,646 tracked paths). Preserve all four empty TypeScript configurations. In each, create the following probe before running `atlas init`.

```sh
mkdir atlasFixture
for name in read write; do
  echo "export function work() { return '$name'; }" > "atlasFixture/$name.ts"
done
printf "import { work } from './read';\\nexport function run() { work(); }\\n" > atlasFixture/index.ts
```

Record one initial `atlas symbols relations --file atlasFixture/index.ts` separately. Alternate the import between `./write` and `./read` for 20 saved changes. Time from file close through `atlas watch --once`, then the same relation query and validation of a newer generation, a single parsed file and the exact resolved target. Use JSON and a monotonic clock. Run `atlas memory status` after verification. Record each child's wall time, CPU and peak KiB from Linux wait4. Include startup. Fail on any timeout, missing target, or incomplete publication and keep the elapsed time.

| Fixture | Verified | Save to verified p95 / max | Watch p95 | Relation p95 | Memory status p95 | Peak child RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Small | 20/20 | 96 / 133 ms | 65 ms | 32 ms | 28 ms | 22,448 KiB |
| Large | 20/20 | 1,860 / 2,537 ms | 1,277 ms | 590 ms | 27 ms | 56,472 KiB |

Terra High independently recomputed the timing results. The small index had a prior pilot whose cumulative memory readings were invalid. The large index was new. The post-exit observations cannot establish WAL high-water or writer duration. Both remain unknown. The results support sharing validation across agents and tabs. They give no evidence that an additional SQLite mapping index would pay for its write cost.

## Matched viewer verification

Use a long-lived observer with identical writes, first without the viewer and then with both tabs. Keep normal telemetry enabled for a separate accounting check. Use the selected fixture plus one small sibling. Each worktree has a parent and three child lanes. Retain one silent lane across a target change. Rotate task updates and synchronize bursts according to the fixture. Space the 20 saves evenly across five minutes, add a 10-save burst at the midpoint and force one disconnect after the burst. Record coalesced revisions against their visible successor, including latency from the original event. Check the last state independently. Also require an actual parent and child on a supported host.

Use the driver monotonic clock. Return a correlated rendered ID after two animation frames as an upper bound on paint. Time opening to usable view, observation to pending, task to highlight, file close to verified mapping, commit to redraw and connectivity restoration with a complete publication to a new snapshot. Record nearest-rank p95, maximum and every violation. Report timed-out samples separately and fail the run. At 20 observations, only one is above p95. Remove live attribution immediately on observed change. Expire unconfirmed evidence after two seconds even during a longer update. Verify before resuming after background-tab suspension.

Test the graph and architecture at the visible limits, with high fan-out and many bindings to one target. Require one observer per checkout, one latest snapshot and pending replacement per tab, and at most one render per animation frame. Keep the same viewport with Follow disabled. Test keyboard, reduced motion, 1280 × 800 and 1920 × 1080 at 100% and 200% zoom.

Sample native and browser process trees and database files every 20 ms. Separate idle and loaded windows. Compare loaded CPU and native RSS with matched observation alone, and tab heap with an idle page. Exclude the existing indexer from retained mapping bytes. Record writer acquisition to commit or rollback and the WAL watermark before checkpoint. Compare retained database size, peak WAL and publication writer p95 with identical actor and source updates. Allow the fixture percentage plus the fixed millisecond allowance for writer p95. Separate inbox occupancy and writer time. Graph reads must never write new graph data.

The browser measurements and four-platform verification are still pending.

## Linux graph service development check

A local optimized build with the shared read-only observer handled 20 searches and 20 graph requests per fixture. Each iteration used a fresh HTTP connection to find `atlasFixture/index.ts` with both content roles and request its outbound one-hop neighborhood on the returned snapshot. Each graph returned the expected `read.ts` target. Measurements include local HTTP and JSON transfer. They exclude browser layout.

| Fixture | First search | Search p95 / max | Neighborhood p95 / max |
| --- | ---: | ---: | ---: |
| Small | 59 ms | 55 / 59 ms | 31 / 36 ms |
| Large | 1,297 ms | 414 / 1,297 ms | 34 / 36 ms |

An earlier optimized implementation reverified the full checkout for each request. Its first large search timed out and reported the deadline after 2,848 ms because the connection waited for worker cleanup. The revised server sends the timeout before joining the bounded worker. The unoptimized large case still hit the deadline on first search and reported it after 1,994 ms. Those diagnostic runs precede the 20-request series and remain separate from installed acceptance.

## Linux graph browser development check

At `19a10c31` the optimized native binary had SHA-256 `a7d2be4202a1aa87f07724cbf1dfe0f8ba61b11a91a8ff45ad4ed96aa71d42d0`. The two fixtures above now also contained an architecture catalog, four assignment records and a registered sibling. A separate local Rust test run was active. These are development observations under load.

Use a 1280 × 800 Chromium tab with reduced motion. After initial results, repeat 20 times per fixture. Find `atlasFixture/index.ts`, click that result and wait for the node with the exact title `atlasFixture/read.ts`. Check HTTP success and response-body bytes. Count two animation frames after the expected control appears. Record elapsed time from the Playwright click request, including actionability checks, and changes in Chromium's cumulative LayoutDuration for each interaction. All 80 interactions completed.

| Fixture and action | Click to paint p95 / max (ms) | Layout p95 / max (ms) | Response bytes |
| --- | ---: | ---: | ---: |
| Small search | 106.10 / 138.86 | 0.91 / 0.94 | 2,601 |
| Small graph | 98.44 / 112.31 | 1.21 / 7.14 | 6,025 |
| Large search | 557.30 / 1,210.51 | 1.27 / 1.27 | 18,624 |
| Large graph | 98.13 / 113.10 | 1.26 / 6.65 | 6,025 |

From navigation through the final graph, the Linux native process used 0.65 CPU seconds in 4.28 seconds on the small fixture and 10.97 in 15.36 on the large fixture. Peak native RSS was 32,032 and 66,280 KiB, respectively. Sampled renderer heap increased by at most 4,061,804 and 3,551,060 bytes over the blank tab. Main database size and modification time remained unchanged. This check excludes installed platform acceptance and the sustained live workspace workload.

## Graph viewport and keyboard verification

On Linux Chromium, the documentation graph at a 420 CSS pixel viewport previously overflowed the page by 47 pixels and split the relation name. A single grid track retained the graph’s intrinsic minimum width. The revised layout keeps scrolling inside the graph and reserves space for the relation. With reduced motion, both the documentation graph and 201-import fixture had zero page overflow at 420, 768, 1024 and 1440 pixels. The installed browser check moves keyboard focus away and back at 420 and 768 pixels and verifies the visible outline and single-line relation name. Terra High reviewed all eight captures. These are Linux observations.

## Graph cancellation and retention

The [native checks](https://github.com/styler-ai/ProjectAtlas/actions/runs/49208566040) at `e54d86f5` passed the installer and Chromium workflows on Linux, Windows, Intel macOS and Apple Silicon. The following measurements use the optimized Linux executable with SHA-256 `212312569ebeb75327ebb4ed73f9c337aa91d7812c02e020a1e5dd73085f67c3`. They cover the graph browser independently of the combined live workspace.

Repeat the 20 search and 20 neighborhood interactions above on each fixture. One preliminary large search returned HTTP 408 at the read limit. A separate cancellation setup missed its initial result within the 7.5-second locator wait. Neither supplied a complete series. The following complete runs used a warmed machine and include the first measured search in each new browser session. Keep the two startup failures separate from these distributions. They preclude a claim of reliable cold-start latency.

| Fixture and action | Click to paint p95 / max (ms) | Layout p95 / max (ms) | Maximum response bytes |
| --- | ---: | ---: | ---: |
| Small search | 108.74 / 122.59 | 0.82 / 0.93 | 2,601 |
| Small neighborhood | 97.93 / 98.10 | 1.25 / 5.29 | 6,039 |
| Large search | 473.86 / 637.00 | 1.30 / 1.30 | 18,624 |
| Large neighborhood | 97.99 / 98.03 | 1.19 / 5.57 | 6,039 |

Native CPU was 0.68 seconds over 4.39 seconds on the small fixture and 9.08 over 12.85 on the large fixture. Peak native RSS was 32,260 and 65,284 KiB respectively.

For the cancellation control, start a new viewer, perform one search and graph cycle, wait 400 ms and sample the native process. Submit the same search in Chromium. Sample Linux process threads and database-related file descriptors at approximately 1 ms intervals. Require both counts to exceed the idle baseline before requesting browser cancellation. Measure from requesting abort through observing both counts back at baseline. Require an aborted fetch and a successful new search and neighborhood each time. Repeat 20 times per fixture, then sample again after one idle second. Collect Chromium garbage before measuring each retained JavaScript heap endpoint.

| Fixture | Aborted and recovered | Release p95 / max (ms) | Native RSS before / after (KiB) | Retained JS heap change (bytes) |
| --- | ---: | ---: | ---: | ---: |
| Small | 20/20 | 6.07 / 6.86 | 23,636 / 23,936 | +272,796 |
| Large | 20/20 | 7.16 / 8.99 | 44,376 / 44,384 | +246,460 |

Both native processes returned to four threads, four database-related descriptors and eleven total descriptors. Database and WAL sizes and modification times were unchanged. These observations measure worker and handle release including browser automation overhead. They cannot establish exactly which SQLite statement was active. The separate cancellation test holds a known read snapshot and verifies WAL checkpoint progress and worker reuse after disconnect and deadline. This short run cannot establish long-term memory behavior.
