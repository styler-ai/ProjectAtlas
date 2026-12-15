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

## Interactive Linux development check

At `16df159c`, Playwright MCP exercised System, Flow, Sequence, UML and Platform on the ProjectAtlas checkout. A wheel step at the center of the first component increased its displayed width by about 49%. The largest measured anchor drift was one CSS pixel per axis. Background dragging by 55 × 26 CSS pixels moved the component by 55 × 25. Selection remained visible after leaving the component. The separate [camera check](check_camera.cjs) also exercises keyboard zoom, Fit, resize, linked drill-down and Back.

Playwright 1.63.0 ran Chrome for Testing 153.0.8010.12 with reduced motion and a disposable profile. A temporary extension applied tab zoom at 100% and 200% on 1280 × 800 and 1920 × 1080 windows. The test confirmed the zoom factor, CSS viewport and device pixel ratio. After Fit and centering the canvas, all 20 combinations had zero horizontal page overflow and no component or connector button outside the canvas. Enter selected the final component and the inspector was reachable by scrolling. At the smaller high-zoom size the details sit below the canvas. Terra High inspected the contact sheet and representative viewport captures. This measures the local Linux build only.

A separate Playwright MCP session used a scripted parent and child in a disposable checkout. Acknowledging a direction moved the followed agent from Recipient to Parent host, where the marker grouped two agents. At 120% diagram zoom, visiting source, Code & Docs Graph and Token Savings and returning preserved the selected component with Follow disabled. Switching agents updated the highlighted location at the same zoom. The [real recipient check](../../architecture-steering-center.md#connect-a-cooperating-agent-host) used a separate process and explicit acknowledgment.

## Two-tab Linux development measurement

At `2d9b22f6`, the optimized Linux binary had SHA-256 `8f357746920d8bc4c673dbd8fba482c8c45cba146558469921525533d254254d`. Each control and viewer run used 60 seconds idle and 300 seconds loaded. Each included 30 saves, eight initial reports and 440 changes. Both tabs displayed the same active checkout and the sibling's agent list. Control used the same host and a 500 ms workspace heartbeat. Sampling every 20 ms excluded the sampler. Both checkouts independently resolved the final read dependency after every run. The browser measurement includes Playwright instrumentation and two animation frames.

| Fixture | Control idle / loaded core % | Viewer native idle / loaded core % | Chromium idle / loaded core % | Control / viewer peak native MiB |
| --- | ---: | ---: | ---: | ---: |
| Small | 4.47 / 6.58 | 4.75 / 6.70 | 28.43 / 31.60 | 30.17 / 29.58 |
| Large | 4.62 / 21.77 | 4.70 / 22.22 | 27.23 / 31.07 | 74.77 / 80.13 |

Both tabs displayed all 440 changes on both fixtures. Small first usable paint was 209 ms in both tabs. Large was 1,173 and 1,166 ms. The large control took about 4.15 seconds to confirm both checkouts. Recovery after reconnecting the first tab took 34 ms small and 115 ms large. The second tab stayed online.

The selected checkout had 240 task changes. For each change, the probe waited for matching task text and a current grouped activity marker. This checks joint visibility and cannot distinguish individual locations within a grouped marker. The small p95 was 137 ms per tab with maxima of 835 and 269 ms. The large p95 was 1,200 and 1,181 ms with maxima of 3,148 and 3,181 ms. Sixteen and fifteen samples respectively exceeded 750 ms. Sibling task text remained visible within 221 ms. Across the large save burst, the first current paint after invalidation reached 3,150 and 3,183 ms from the first save. Individual overlapping saves cannot be attributed to an exact generation from paint order alone.

This run failed the idle and large highlight targets. During a separate idle diagnostic, simultaneous reads contended for the registry lock and temporarily removed valid markers. Two tabs also rewrote identical status and age text every heartbeat. Repeat the workload after repairs. Writer timing, exact per-publication correlation and installed acceptance remain open.

### Large checkout after observer and policy changes

At `d21e17b7`, Linux binary SHA-256 `72f9f34a2c62d87372e68949770f582856eac270ee2c140bd268898fe606be2a` completed a single large viewer repeat with the same 60-second idle and 300-second loaded windows. Both final read dependencies verified independently. Both tabs displayed all 440 task changes. For the 240 selected-checkout changes, joint task and current marker p95 measured 854 and 852 ms. Each tab exceeded 750 ms on 16 changes. The 30 saves showed pending or published status within 100 ms. Return to current after invalidation measured 2,571 and 2,570 ms at p95 with one first save above three seconds on each tab. The same attribution limits apply to overlapping saves.

Idle CPU measured 3.00% native plus 2.38% Chromium. This repeat still fails both the combined 5% idle and 750 ms highlight limits. It supplies no new matched control or writer evidence.

### Incremental owner lookups

Profiling the large fixture identified repeated scans during incremental graph staging. The direct source set and its dependency closure each require the persisted size of prior facts. Although the SQL named both covering indexes, the planner could read every export and dependency twice before joining the project singleton. The previous test checked the names and missed scans through aliases.

A read-only diagnostic on the same published VS Code database queried `atlasFixture/index.ts`. Both versions returned 38 retained-size rows. Before the change the query took 106–116 ms per warm invocation. With project and path selected before looking up each owner it took about 1 ms or less. This measurement excludes the writer and the rest of the refresh. The bundled SQLite test now requires two project/path searches per owner index at 1, 2 and 400 input paths. Existing high-degree, missing-witness, identity and exact accounting checks still apply. The separate publication check for unresolved document reasons continues to validate the full invariant.

### Large viewer after the owner lookup and lease changes

The optimized Linux build at `6f36e576` had SHA-256 `8e9a9823c1186a198d19a1a10d86622909dc7044d141f87ce1a8953a04b10a3b`. This diagnostic ran the viewer before the control. It does not qualify as the prescribed control-first comparison. Both tabs displayed all 440 changes over five minutes.

After the viewer stopped, separate `atlas --format json symbols relations --file atlasFixture/index.ts` reads each returned one resolved import to `atlasFixture/read.ts`. The retained JSON receipts are `paired3-large-tabs-large-proof.json` for generation 150 and `paired3-large-tabs-large-sibling-proof.json` for generation 1. Neither contained the alternate write target.

| Observation | 1280 × 800 | 1920 × 1080 |
| --- | ---: | ---: |
| First verified marker after two animation frames | 2,989 ms | 2,979 ms |
| Selected task and current marker together, p95 of 240 | 669 ms | 669 ms |
| Sibling task visible, p95 of 200 | 138 ms | 138 ms |
| Pending or published, p95 of 30 saves | 108 ms | 103 ms |
| Current after invalidation, p95 of 30 saves | 2,188 ms | 2,202 ms |

Each tab took over 750 ms on six selected tasks, with a maximum of 2,561 ms. The first save took 3,060 ms to return to current. Every save had a pending or published indication within 120 ms. The raw report waited for another paint after each save and measured 886 and 885 ms at p95. The table counts a visible historical state at file close as zero delay. Nine saves in the burst fell within that state on each tab, so they needed no new transition to remove attribution. During the burst, two sibling tasks were visible only while the selected checkout was historical. The sibling list is measured independently of the selected diagram. Four agents shared one location, so this measures a grouped marker and the corresponding task text. Overlapping saves can share a verified successor. This does not measure individual commit times. The disconnected tab recovered in 52 ms after connectivity returned.

The 60-second idle interval used 3.23% of one core in the native process and 1.45% in Chromium. Loaded use was 20.86% and 10.22%, respectively. Peak native RSS was 93.35 MiB. Neither tab exceeded 2.86 MiB of sampled JavaScript heap.

### Matched Linux repeat before handoff renewal

On the same optimized 6f36e576 runtime, the control waited for its final request before shutdown. Both control and viewer finished on each repository and verified both final dependency targets. Each tab displayed all 440 changes over five minutes. These figures precede the new handoff renewal code.

| p95 by tab | Small | Large |
| --- | ---: | ---: |
| Selected task with marker | 128 / 116 ms | 645 / 639 ms |
| Pending or published | 90 / 91 ms | 92 / 106 ms |
| Current after invalidation | 358 / 377 ms | 1818 / 1805 ms |

The slowest large-checkout return to current was 1917 ms. Five and four selected-task observations exceeded 750 ms. Large-checkout idle CPU over 60 seconds was 3.18% native plus 1.43% Chromium on one core. Loaded CPU was 20.59% plus 10.13%. Peak native RSS was 92.96 MiB.

## Publication and redraw timing before faster observation

On Linux at `9d9664d5`, four optimized runs each completed 30 saves and 448 task observations including initial admissions. The CLI independently verified both final dependencies in every run. A separate read-only observer sampled the selected generation every five milliseconds. A native trace measured acquisition through release of the SQLite WAL writer lock. Each generation transition matched exactly one writer interval. For each tab the elapsed time starts at the lower end of the sampled commit bracket and ends at the two-frame observation of a current marker with the corresponding revision. Count an unseen revision against its first visible successor.

| Fixture | Control and viewer publications | Publication writer p95 in ms, control and viewer | Redraw p95 in ms, tabs 1 and 2 | Worst redraw in ms |
| --- | --- | --- | --- | --- |
| Small | 26 and 28 | 16.34 and 15.06 | 482.74 and 483.13 | 539.98 |
| Large | 20 and 20 | 1,572.54 and 1,613.98 | 261.41 and 244.58 | 274.01 |

The small burst coalesced six publications per tab. Two per tab exceeded 250 ms in the second group and one in the first. No large publication needed a successor. Both publication writer comparisons were within the relative allowance. The large writer duration remains material. These instrumented runs overlapped development work and measure neither isolated CPU nor installed acceptance. The small redraw limit failed.

The next trial accelerates change hints for 300 ms after a verified revision transition. A failed verification discards cached evidence. The observer retains only the previous publication’s timing and revision for scheduling the next successful read. Quiet confirmations cannot prolong the interval. Browser retries accelerate briefly on invalidation or revision change. The two-second expiry and verification requirements are unchanged.

## Publication timing after faster observation

On Linux at `e21507e6`, the optimized executable had SHA-256 `9f0dfe36f08f206486552d52514fb6ccfbd325d71c350007bd01fb5f11debc11`. We repeated the preceding writer and redraw diagnostic with 30 saves and 448 task observations including initial admissions per run. The first small viewer stopped during idle, before the saves. Its replacement ran the whole workload. Both final dependency targets matched in all four completed runs.

| Checkout | Publications per run | Control writer p95 / max (ms) | Two-tab writer p95 / max (ms) | Redraw p95 / max by tab (ms) |
| --- | ---: | ---: | ---: | --- |
| Small | 30 | 17.071 / 20.153 | 18.189 / 18.967 | 117.565 / 148.255 and 231.385 / 329.892 |
| Large | 20 | 1484.577 / 1586.783 | 1201.524 / 1265.894 | 182.902 / 191.080 and 198.481 / 212.774 |

Writer durations cover the exclusive locks attributed to publications. Independent SQLite reads bracketed every observed transition within 5.5 ms. The small tabs skipped two and five intermediate revisions respectively. We charged each skipped revision until a successor appeared. One wait exceeded 250 ms, when the second tab advanced from revision 16 to 19. Both tabs met the p95 limits of 250 ms on small and 400 ms on large. Neither large tab skipped a publication. Tracing and concurrent host work limit comparisons of writer cost. CPU and memory require separate untraced measurement on the integrated build.

## Integrated Linux resource check

The optimized Linux candidate at `01bcb73a` had SHA-256 `37b50d74836d86e23590f9390514c6e07e5f26c5bb51df6bb131626b3b458f52`. The untraced control and two-tab Chromium trial used the same executable. Each trial included a minute idle, five minutes loaded, eight initial admissions, 440 subsequent task changes and 30 saves. A separate CLI read verified both final dependencies. A selected task counts as highlighted only when a two-frame observation contains the exact task, a current snapshot and all four mapped agents on Entry. The other checkout contributes task visibility only. These observations cannot distinguish one agent's independently moving marker when all four share the same target.

On the small checkout, both tabs displayed every change. The first tab recovered 25 ms after connectivity returned. Neither tab retained a marker in a sampled disconnected or reconciling state. All 30 saves produced an indication and a subsequent current mapping. A save while reconciliation was already visible counts as zero additional delay to pending. This measures the displayed state. It does not prove a distinct intermediate publication for every save in a burst.

| Small checkout, milliseconds | Tab 1 | Tab 2 |
| --- | ---: | ---: |
| Open to current marker | 295 | 291 |
| Selected task and four-agent marker, p95 / max | 130 / 242 | 137 / 242 |
| Sibling task visible, p95 / max | 146 / 213 | 145 / 226 |
| Pending or published, p95 / max | 93 / 95 | 94 / 95 |
| Current after invalidation, p95 / max | 171 / 179 | 170 / 179 |

The small two-tab run used 4.62% of one core idle, including Chromium. Loaded CPU was 15.23% versus 5.24% for the control. Additional sampled native peak RSS was 1.16 MiB, tab heap rose at most 2.32 MiB over the initial readings, and peak WAL increased by 0.016 MiB. Peak database lengths matched. Process-tree RSS can count shared pages more than once. Sampling every 20 ms cannot prove the true peak between samples. These measurements do not replace instrumented writer timing or installed platform checks.

The large checkout used VS Code after the populated policy upgrade. Both tabs displayed all 240 selected and 200 sibling changes, and neither retained a marker in sampled disconnected or reconciling states. The first tab recovered in 36 ms. Pending and verified observations covered all 30 saves on both tabs.

| Large checkout, milliseconds | Tab 1 | Tab 2 |
| --- | ---: | ---: |
| Open to current marker | 895 | 885 |
| Selected task and four-agent marker, p95 / max | 675 / 1905 | 669 / 1906 |
| Sibling task visible, p95 / max | 154 / 259 | 140 / 257 |
| Pending or published, p95 / max | 91 / 99 | 95 / 99 |
| Current after invalidation, p95 / max | 1807 / 1907 | 1807 / 1907 |

The large highlight p95 met the 750 ms target. Individual waits exceeded it six times on the first tab and five on the second. At second 143 the waits were 760 and 759 ms. All four selected tasks at the second 150 burst took 1904–1906 ms. At second 155 one task took 836 ms on the first tab. During invalidation the viewer withheld the current marker until verification completed.

With both tabs, idle CPU used 4.65% of one core. Loaded CPU used 32.12% versus 20.83% in the control. Peak native RSS was 91.12 MiB versus 97.79 MiB in the control. The lower sample does not establish a memory saving. Tab heap increased by at most 2.48 MiB over initial readings. Peak database and WAL lengths matched the control. All four trials finished and both dependency targets matched after each trial.

### Large graph reopening with the integrated Linux package

At `82ade45e`, two fresh viewer processes used the same populated large checkout and the verified Linux release archive. The first opening took 5.11 seconds. The first Find reached the two-second read deadline (HTTP 408 after 2.03 seconds). The remaining 19 searches and 19 corresponding graph opens succeeded. The second opening took 2.45 seconds and all 20 searches and 20 graph opens succeeded. Neither run flushed the operating system cache. These observations include the initial failure and do not establish a guaranteed cold-start time. The deadline bounds read work even when a result cannot be shown.
