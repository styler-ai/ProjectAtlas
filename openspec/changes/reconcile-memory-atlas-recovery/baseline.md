# Linux recovery baseline

At `cb0c4506` use the [project recovery fixture](../../../crates/projectatlas-core/src/memory/fixtures/projectatlas-recovery.json) and the [staged CLI](design.md#development-baseline). Set `PROJECTATLAS_NO_TELEMETRY=1` for every invocation and request global `--format json`. Use a new temporary checkout with a reader importing storage, one test caller, a specification backlink, root instructions and a one-element reader flow. Run `atlas init` and `atlas memory read --source`. Use `atlas memory update --input -` to admit the fixture goal and skill routes plus a reviewed file reference to reader.ts. Admit lead, database and browser assignments for issues 493, 314 and 767 respectively. Make the last two children of lead. Write each actor’s private checkpoint after admission.

After one warm browser read, time each child process through JSON decoding using a monotonic clock. Cycle lead, database and browser seven times with `atlas memory read --input -`, agent scope, exact target and `source=true`. Each read confirmed generation one, sequence seven and private progress only for the selected actor. Compare SHA-256 of the database and any nonempty WAL before and after the batch. Then use `atlas memory update --input -` to replace the browser checkpoint 21 times with its unchanged assignment revision and the preceding checkpoint revision. Final sequence was 28.

Values below are milliseconds in capture order, rounded to three decimal places. Compute percentiles from the original observations, with the twentieth sorted sample for p95. The retained measurement script SHA-256 is `09affd3d4277e1682dd34426e6075504be7b0400cb3c388d3fd41e34530a7ba5`.

```text
read_ms [33.974, 34.565, 34.428, 32.475, 32.722, 44.434, 33.221, 33.704, 33.11, 34.558, 34.386, 43.811, 31.106, 32.801, 32.35, 30.742, 34.774, 32.369, 32.507, 34.955, 32.338]
before {'projectatlas.db': '3e146732951a87b0f1c7055012e7b0b0157629c9cc4d19cf55d508c042a40a2e'} after {'projectatlas.db': '3e146732951a87b0f1c7055012e7b0b0157629c9cc4d19cf55d508c042a40a2e'}
write_ms [42.438, 41.671, 42.709, 41.83, 42.104, 40.882, 40.341, 42.116, 41.763, 43.147, 41.099, 42.108, 45.155, 41.792, 41.2, 48.03, 42.117, 43.126, 45.06, 43.928, 41.929]
```
