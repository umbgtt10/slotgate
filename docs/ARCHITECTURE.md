# Architecture

How a `slotgate` invocation flows through the code. This is a map of what
exists today, not a decision record — see `docs/ADRs/` for the "why" behind
these shapes, and `docs/SLOT-ALLOCATION.md` for the slot-to-port-range
mechanism itself.

---

## Two crates

| member | package | library | holds |
|---|---|---|---|
| `core/` | `slotgate-core` | `slotgate` | every decision a run makes: `#![no_std]`, no dependencies, technology only through the traits in `traits/` |
| `cli/` | `slotgate` | `slotgate_cli` | the binary, `GateArgs` (clap), the composition root `EntryPoint`, the executor and slot pool (tokio), and the adapters that implement core's traits |

`cli` depends on `core`, never the reverse. See
`docs/ADRs/ADR-TechnologyFreeCore.md`.

## Pipeline

```
cli: main -> GateArgs (clap) -> EntryPoint::run(args)
       GateConfig::from(args)                  the paths become text
       compose PreBuildRunner, DiskSourceTree, TestListRunner, WallClockSeed,
               StdConsole and
               Executor(max_parallel, PortRangeAllocator,
                        JobRunner(ProcessJobLauncher, TokioJobClock))
core:  GateRunner::run(config) -> GateVerdict
         1. PreBuildResolver::discover(&config) -> Option<test binary>
              no --pre-build-program: nothing runs and nothing is found
              otherwise: print the command, run it through PreBuild, and
              print the test executable it named, if any
            PreBuildResolver::with_test_binary(&config, found) -> GateConfig
              a test executable found becomes the effective program, with
              standard libtest args; without one the arguments pass through
              untouched
         2. JobSource::apply(effective) -> GateConfig
              fills in `jobs` from whichever of --jobs, --jobs-path or
              --jobs-file was given, reading through SourceTree; stating more
              than one is an error
         3. ScanCrossCheck::verify(found, &effective)
              only for --jobs-path with a test executable found: the
              executable's `--list --format terse`, through TestLister; a
              test it lists that the scan did not find fails the run
         4. JobListBuilder::build(&effective) -> Vec<Job>
              one Job per name, every {job} token substituted
         5. JobOrder::apply(jobs, &effective) -> Vec<Job>
              shuffled only when --random, always from a seed it prints:
              a Fisher-Yates walk over SplitMix64's draws
         6. print the plan
         7. JobExecutor::execute(jobs, print each outcome as it completes)
              JobScheduler, per job in the order handed over:
                Slots::acquire_slot      -> HeldSlot (waits for a free slot)
                PortRangeAllocator       -> PortRange for that slot index
                JobRunner::start         -> StartedJob (the process starts)
                TaskSpawner::spawn       -> a task: JobRunner::finish -> JobOutcome
         8. RunSummary::from_outcomes(&outcomes); print it; its verdict
cli:   EntryPoint::exit_code(verdict) -> ExitCode
```

`main.rs` is a shim — it parses `GateArgs` and calls `EntryPoint::run` — and
`EntryPoint` only composes. Every step that decides lives in core, because a
binary entry point is unreachable from integration tests and because core's
tests need nothing real. See `docs/ADRs/ADR-EntryPointIsAShim.md`.

## Ports

Every piece of technology reaches core through a trait in `core/src/traits/`,
implemented in cli and, for core's own tests, by fakes in `core/tests/support/`:

| trait | answers | cli |
|---|---|---|
| `SourceTree` | whether a path exists, a file's text, every `.rs` file under a root, read | `DiskSourceTree` |
| `PreBuild` | the test executable a one-time build produced, if any | `PreBuildRunner`, with `CompilerArtifactParser` |
| `TestLister` | what a test binary prints when asked to list its tests | `TestListRunner` |
| `Console` | where each line goes, stdout or stderr, as it happens | `StdConsole` |
| `SeedSource` | a seed nobody chose | `WallClockSeed` |
| `JobClock` | a reading, and a deadline | `TokioJobClock` |
| `JobExecutor` | every job run, as many at once as there are slots | core's `JobScheduler`, which cli's `Executor` puts on Tokio |
| `Slots`, `HeldSlot` | a slot, waited for until one is free, held until dropped | `SlotPool`, `SlotGuard` |
| `TaskSpawner` | a job's task run beside the others | `TokioTaskSpawner` |
| `JobLauncher` | a job's process, started | `ProcessJobLauncher` |
| `RunningJob` | that process: waited on, killed, its stdout read | `ChildProcess` |

What the ports carry sits in `core/src/model/`, below `traits/`: a `Job`, its
`JobOutcome` and `JobStatus`, a `LaunchRequest` and its `EnvironmentVariable`s,
`ConfigFailure`, `ReadFailure` and `RustFile`. `LaunchedJob`, which holds a
`RunningJob`, sits in `traits/` beside it. So `config/` and `execution/` depend
on `traits/` and `model/`, `traits/` on `model/` alone, and `execution/` on
`config/` but never the reverse: the folder tree one DAG, as cargo-mudball4rust
holds it.

`ports/` in core is the other kind of port: network port ranges.

## Components

| Type | Where | Responsibility |
|---|---|---|
| `GateArgs` | cli `invocation/gate_args.rs` | clap parsing; the whole configuration surface |
| `EntryPoint` | cli `invocation/entry_point.rs` | composes the real parts, maps the verdict to the exit code |
| `GateConfig` | core `config/gate_config.rs` | the configuration as core reads it, its paths as text |
| `GateRunner` | core `execution/gate_runner.rs` | wires pre-build → jobs → execution → summary, returns the verdict |
| `PreBuildResolver` | core `config/pre_build_resolver.rs` | the test binary the pre-build found, and the arguments a run uses once it has spoken |
| `JobSource` | core `config/job_source.rs` | decides where the job names come from, and refuses more than one source |
| `TestPathScanner` | core `config/test_path_scanner.rs` | the names a tree contains, composed from the tree and the two below |
| `ModulePath` | core `config/module_path.rs` | where a file sits, said the way Rust says it |
| `TestNameReader` | core `config/test_name_reader.rs` | the test names one file declares: from each harness attribute opening a line, past what may stand before an item, to the function's name |
| `OuterAttribute` | core `config/rust_text/outer_attribute.rs` | one `#[...]` at the start of a text: where it ends, and whether its path ends in `test` |
| `ItemPrelude` | core `config/rust_text/item_prelude.rs` | what may stand between an attribute and its item -- whitespace, comments, other attributes -- passed over |
| `FunctionHeader` | core `config/rust_text/function_header.rs` | the name a function's header declares, past its visibility and qualifiers |
| `BracketGroup`, `BlockComment`, `StringLiteral`, `Identifier` | core `config/rust_text/` | where a bracket group, a nested block comment and a string literal end, and the identifier a text opens with |
| `ScanCrossCheck` | core `config/scan_cross_check.rs` | holds a `--jobs-path` scan to the discovered test binary's own list; a listed test the scan missed fails the run |
| `JobListBuilder` | core `config/job_list_builder.rs` | expands the names into `Job`s, substituting `{job}` |
| `JobOrder` | core `execution/job_order.rs` | the order jobs reach the pool; shuffles when `--random`, from a printed seed |
| `SplitMix64` | core `execution/split_mix64.rs` | the shuffle's numbers: an endless stream from one seed, held to SplitMix64's published outputs |
| `JobScheduler` | core `execution/job_scheduler.rs` | takes the slots one job at a time in the order handed over, starts each job there, hands only the waiting to a task |
| `JobRunner` | core `execution/job_runner.rs` | what a job is handed — its port range, its name, its log directory's name — its start, and its outcome |
| `JobWatch` | core `execution/job_watch.rs` | a running job's ending: exited, or timed out and killed; "running 0 tests" is a failure |
| `PortRangeAllocator` | core `ports/port_range_allocator.rs` | slot index → `PortRange` |
| `PortRange` | core `ports/port_range.rs` | a `base`/`count` window, with a saturating `end()` |
| `FilesystemSafeName` | core `execution/filesystem_safe_name.rs` | maps a job name to a directory name |
| `OutcomeLine` | core `execution/outcome_line.rs` | renders one completed job |
| `RunSummary` | core `execution/run_summary.rs` | tallies outcomes, decides success and the verdict |
| `Executor` | cli `execution/executor.rs` | core's scheduler on Tokio: the slot pool and Tokio's tasks |
| `TokioTaskSpawner` | cli `execution/tokio_task_spawner.rs` | a job's task on Tokio's runtime |
| `SlotPool` | cli `execution/slot_pool.rs` | semaphore plus free-slot queue |
| `SlotGuard` | cli `execution/slot_guard.rs` | holds a slot for a job's lifetime, releases it on drop |
| `ProcessJobLauncher` | cli `system/process_job_launcher.rs` | the job's log directory and files, its environment, its process |
| `ChildProcess` | cli `system/child_process.rs` | waits on, kills and reads the log of one job's process |
| `TestListRunner` | cli `system/test_list_runner.rs` | runs a test binary to list its tests, and hands back what it printed |
| `RustFileFinder` | cli `system/rust_file_finder.rs` | every `.rs` file under a path, in a settled order |

## Data model

| Type | Scope | Carries |
|---|---|---|
| `Job` | one job to run | name, program, fully-substituted args |
| `LaunchRequest` | one job to start | program, args, its environment, its log directory's name |
| `PortRange` | one slot's window | `base`, `count` |
| `JobStatus` | one finished job | `Passed`, `Failed`, `TimedOut` |
| `JobOutcome` | one finished job | job name, status, duration, stdout and stderr paths |
| `RunSummary` | one whole run | counts per status |
| `GateVerdict` | one whole run | `Passed`, `Failed` |

## Concurrency

Core decides the order; cli supplies the semaphore and the tasks.

`JobScheduler::run_all` walks the jobs in the order handed over. For each it
waits for a slot -- a permit of the semaphore of `--max-parallel` permits --,
starts the job's process in that slot's port range, and only then spawns a task
that waits for the process to end and gives the slot back. So the jobs start in
the order handed over, whatever order the runtime runs their tasks in: at one
slot each starts once the one before has finished, and above one each waits for
a slot in turn, so only how much they overlap varies. With `--random` that
order is the seeded one, and the same seed starts the jobs in the same order
every run. A task is spawned only once its job holds a slot, so live tasks are
bounded by `--max-parallel`, not by the length of the job list.

Two orderings coexist deliberately:

- **completion order** — the outcome callback fires from inside each task as it
  finishes, so the per-job lines print as they land
- **submission order** — `run_all` collects results by awaiting handles in the
  order jobs were given, so `Vec<JobOutcome>` and the final summary are stable
  regardless of who finished first

Each task owns its slot -- the guard holds an owned permit -- and gives it back
when it ends; the job runner is shared across tasks as an `Arc`, being stateless
with respect to the job.

## Process handling

`JobRunner::start` asks the launcher for the job: its program and arguments, the
slot's port range under the configured variable names, its name unsanitised as
`SLOTGATE_JOB_NAME`, and a log directory named by
`FilesystemSafeName::sanitize`. `ProcessJobLauncher` creates that directory
under `--log-dir`, opens `stdout.log` and `stderr.log`, tells the job its
directory as `SLOTGATE_JOB_LOG_DIR`, and hands the two files directly to the
child as its stdio — output streams to disk rather than being buffered in
memory.

`JobRunner::finish`, in the job's task, has `JobWatch` race the child's wait
against the clock's deadline, the wait polled first. Four outcomes:

| Result | Status |
|---|---|
| exited, success | `Passed`, unless its stdout says `running 0 tests` |
| exited, non-zero | `Failed` |
| wait errored | `Failed` |
| timed out | child killed, `TimedOut` |

A `TimedOut` job counts as a failure in `RunSummary::is_success`. A gate that
reported green on a hung suite would be worse than one that reported nothing.

## Related

- `docs/SLOT-ALLOCATION.md` — the slot-to-port-range mapping and its guarantee
- `docs/ADRs/` — why slots own ranges, why pre-build discovery exists, why jobs
  are told their own log directory, why `main` is a shim, why the core is
  technology-free, and why the test binary checks a scan
- `docs/ROADMAP.md` — what ships today and what comes next
