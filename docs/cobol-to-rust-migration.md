# Plan a COBOL-to-Rust migration with ProjectAtlas

Use the call graph to identify a small behavior to preserve, then read the current source for the data, side effects, and cases the graph leaves open. This example follows `DEPTPAY`, a single training program from the [Open Mainframe Project COBOL Programming Course][course], pinned to commit `780b1c9624e066b9d784a738896e493282c5fbf4`.

## Trace the program

ProjectAtlas reads COBOL source as UTF-8. Convert legacy code pages to UTF-8 before indexing and preserve the fixed or free record layout. If a current-source summary returns `verification_incomplete` for invalid UTF-8, correct the source encoding and run `atlas watch --once` before relying on navigation.

Use ProjectAtlas 0.6.0-rc1 or later with a fresh directory containing just the pinned file. From a Git clone of the course, extract the file into a fresh sibling directory. Keep the clone’s parent on a supported local filesystem so ProjectAtlas can create the SQLite database.

```bash
revision=780b1c9624e066b9d784a738896e493282c5fbf4
source='COBOL Programming Course #4 - Testing/Labs/cbl/DEPTPAY.CBL'
fixture=$(mktemp -d "$PWD/../projectatlas-cobol.XXXXXXXX")
git archive "$revision" "$source" | tar -xf - -C "$fixture"
cd "$fixture"
atlas init
```

Inspect the calls from the program entry and the incoming call to the calculation paragraph. Open the recorded occurrences and the source ranges that define the data, calculation, and output.

```bash
atlas --format json symbols relations --file "$source" --symbol DEPTPAY \
  --relation calls --include-occurrences
atlas --format json symbols relations --file "$source" --symbol AVERAGE-SALARY \
  --direction inbound --relation calls --include-occurrences
atlas slice "$source" --start-line 5 --end-line 17
atlas slice "$source" --start-line 19 --end-line 27
atlas slice "$source" --start-line 29 --end-line 35
```

With MCP, use `atlas_symbol_relations` with the same file, symbol, direction, `relation: "calls"`, and `include_occurrences: true`, scoped to the exact fixture `project_path` or its registered `worktree`. Use `atlas_slice` for the same ranges.

The outbound results resolve the two `PERFORM` sites. `DEPTPAY` invokes `AVERAGE-SALARY` at line 15 and `DISPLAY-DETAILS` at line 16. The inbound result identifies `DEPTPAY` as a caller of the calculation paragraph at line 15. The coverage is partial. These rows ground the walkthrough in the visible code. A full migration also needs evidence for callers outside this fixture, such as a batch job or invocation configuration. [Program entry][entry]

## Write the behavior-preservation plan

1. Define a typed Rust department record. The original working storage has fixed-width text fields, a three-digit employee count, and unsigned salaries with two implied decimal places. Represent salaries as integer cents or an exact decimal, and keep field width and character encoding decisions at the relevant input or output boundary. [Record declaration][record]
2. Isolate calculation from output. The original sets 19 employees and a total salary of `111111.11`, then divides into the two-decimal result field. Compare the Rust implementation with the intended COBOL runtime before choosing the division policy. This example's quotient falls below half a cent past the lower result, so truncation and rounding to nearest would agree. Add a discriminating case such as `1.00 / 6`. Measure division by zero and the numeric limits before choosing how the Rust version handles those cases. [Calculation paragraph][calculation]
3. Keep the rendered output stable. On Linux, GnuCOBOL 3.2 printed the salary field as `000584795`, the headcount as `019`, and the first name on both manager lines. The line labeled `Manager NAME` reads `MANAGER-FNAME` even though the last name was populated. Capture the full output from the intended COBOL runtime and compare line order, labels, padding, and numeric representation. Record any deliberate requirement to change those details. [Display paragraph][display]

The call graph and source slices explain the observed report. Before signing off on a port, compare the Rust implementation against the target runtime on the boundary cases and check source or operational evidence for any external caller.

[course]: https://github.com/openmainframeproject/cobol-programming-course/tree/780b1c9624e066b9d784a738896e493282c5fbf4
[record]: https://github.com/openmainframeproject/cobol-programming-course/blob/780b1c9624e066b9d784a738896e493282c5fbf4/COBOL%20Programming%20Course%20%234%20-%20Testing/Labs/cbl/DEPTPAY.CBL#L5-L13
[entry]: https://github.com/openmainframeproject/cobol-programming-course/blob/780b1c9624e066b9d784a738896e493282c5fbf4/COBOL%20Programming%20Course%20%234%20-%20Testing/Labs/cbl/DEPTPAY.CBL#L14-L17
[calculation]: https://github.com/openmainframeproject/cobol-programming-course/blob/780b1c9624e066b9d784a738896e493282c5fbf4/COBOL%20Programming%20Course%20%234%20-%20Testing/Labs/cbl/DEPTPAY.CBL#L19-L27
[display]: https://github.com/openmainframeproject/cobol-programming-course/blob/780b1c9624e066b9d784a738896e493282c5fbf4/COBOL%20Programming%20Course%20%234%20-%20Testing/Labs/cbl/DEPTPAY.CBL#L29-L35
