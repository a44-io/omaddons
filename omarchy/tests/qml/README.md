# The widget's QML tests

`scripts/widget-test.sh` runs them in step 4 of the widget pipeline (`argc widget-test`, and
the gate when anything under `omarchy/` changed): `qmltestrunner` over every `tst_*.qml`
here, offscreen, in UTC, over a copy of the plugin in `$OMADDONS_WIDGET_OUT/plugin` with the
fixtures step 1 wrote and the stubs in `imports/`. Every run goes through the script's
`qml_run`: no message budget (`-maxwarnings 0`), and standard output piped through the
journey log's demultiplexer (`../journey_log.js`), which passes every line through except
the journey records. The pipeline's exit status is still qmltestrunner's. The journey log's
self-test (`../journey_log/selftest.js`, with its planted subject `tst_planted.qml`) runs
after the suite.

`kit/README.md` covers the other mode, `argc widget-snapshots`.

## Journey logs

A player journey (`tst_journeys.qml`) writes a step log, so a failing journey can be
diagnosed from its log alone. It is the QML side of the Rust tests' `TestLog`
(`tests/common/tlog.rs`), in the same format:

```
target/tmp/test-logs/widget/<TestCase>.<function>[.<tag>]/steps.jsonl
target/tmp/test-logs/widget/<TestCase>.<function>[.<tag>]/transcript.md
```

`<target>` is cargo's target directory, so `argc land`'s candidate tree keeps its own. A
rerun replaces a test's directory. A test that never logs gets none.

When a test that logs fails, or the runner dies under it, standard error gets its tail:

```
journey log: target/tmp/test-logs/widget/Journeys.test_j4_undo_yesterday_by_keys_540/transcript.md
last 20 of 74 records:
  #55 step 5: Yes: the undo applied
  …
  #74 end: failed
```

`OMADDONS_TEST_LOG=verbose argc widget-test` also prints every record's one-line summary
as it arrives (`[journey widget::<test> #<seq>] …`). Any other value is an error: the
demultiplexer names the accepted values, writes nothing and exits 2.

### Writing one

`JourneyLog.js` (`.pragma library`, imported as `JourneyLog`):

```qml
log = JourneyLog.open(testCase, { "journey": "J4 undo yesterday", "width": 540, "mouse": false,
  "zoom": 1.0, "registry": ProcessRegistry, "quickshell": Quickshell,
  "home": Quickshell.env("HOME"), "window": testCase.Window.window,
  "frame": function() { return testCase.frame } })
log.step("History")                           // a phase: later records carry its label
log.input("key", "7")                         // what the player did
log.sees("the History view")                  // what the player sees, read from the frame
log.compare(rows.length, 11, "eleven changes")  // assertions name their step when they fail
log.close()                                   // in cleanup(), before the frame goes
```

| Method | Writes |
|---|---|
| `open(testCase, opts)` | `journey`: its name, width, by mouse or keys, text zoom |
| `step(label)` | `step`: its index, label, ms since open, and the journey's `file:line (function)` |
| `input(how, target, text?)` | `input`: `how` is key, keys, click, type, wheel or signal |
| `sees(label)` | `sees`: the view, phase and focus, the top page, an open sheet, the built rows, the cursor, the toast, the activity bar, the failure card and the card |
| `answered(words, fixture, exit)` | `answered`: which fixture answered which command |
| `note(text)` | `note` |
| `secret(value)` | nothing: the value is `<redacted>` from then on |
| `compare(actual, expected, label)`, `verify(condition, label)` | `assert`; on a failure also `failure` and a `sees` "at the failure", then QtTest's failure |
| `tryVerify(fn, timeout, label)`, `tryCompare(obj, prop, value, timeout, label)` | `waited` when it holds; else `failure` (with the time waited) and a `sees`, then QtTest's failure |
| `close()` | a `sees` "at the end", then `close` |

Every method first records what ran since the last record: `ran` for each launch in the
registry (its argv, environment and whether standard input is open), each detached start
and each `execDetached`, and `stdin` when a launch's standard input grew or closed. A
`ProcessRegistry.reset()` is followed, not mistaken for nothing new.

A failing assertion made through the log fails with `step N "<label>": <assertion's label>
(<file:line (function)>)`, so qmltestrunner's own `FAIL!` line names the step. Its `Loc:`
line names `JourneyLog.js`, because QtTest takes the place from whatever called `compare`:
read the message's `file:line` instead.

The demultiplexer adds its own records: `header` first (`format: 1`, `suite: "widget"`,
`test`, `started_at`, `mode`), `qt` for the test's other qmltestrunner messages, `result`
for its `FAIL!`, `XPASS`, `SKIP` or `XFAIL` line with the `Actual`, `Expected` and `Loc:`
lines under it, `capped` past 16 MiB, and `end` last, with an outcome: `passed`, `failed`,
`skipped`, or `incomplete` when no result came (a crash or a kill). It numbers `seq`;
every record has `kind` first and `seq` second.

The transcript reads like tlog's: `# widget :: <test>`, a `##` line per journey, a `###`
line per step with its `file:line`, then bullets for inputs, runs, answers and passing
asserts, a block for each `sees`, a differing assert as fenced `expected:` and `actual:`
JSON, the failure and qmltestrunner's own lines fenced, and the `end` line.

### Privacy

A widget test can type a token (Settings will take a GitHub token), so the log keeps
tlog's rules, and adds one for fields that hide their text:

- A value given to `log.secret`, at least 8 characters, is `<redacted>` in every later
  record, keys included. A failing comparison that holds one fails through `verify`, so
  qmltestrunner prints no `Actual` or `Expected` line with it.
- Text typed into a field whose name says token, secret, credential or password is
  recorded by its length only. An environment variable so named is `<redacted>`.
- A field whose `echoMode` hides its text (or the kit TextField's `password: true`) is
  `<hidden field: N chars>` in a `sees`: its `text` is the raw value.
- Standard input is its byte count only.
- The synthetic home is `<home>` and the plugin copy `<plugin>`, at path-component
  boundaries. The demultiplexer also writes `--out` as `<out>` and the repository as
  `<repo>` in records and tails, and, as a backstop, redacts GitHub's token shapes
  (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`) everywhere it writes, the
  passed-through lines included. The backstop knows only those shapes.

### Conventions

- Every journey logs: `journal(name, width, mouse)` first, and `cleanup()` closes it.
- Each phase of the journey is a `log.step`, named as the player would say it.
- Every assertion goes through the log (`log.compare`, `log.verify`, `log.tryVerify`, or
  the journey file's `check` and `waitFor` helpers), with a label.
- `log.sees` after each step that changes what the player sees.
- Keys go through `key()` and `keys()`, clicks through `click()`, typing through
  `type(field, text)` (recorded under the field's name), answers through `settle()` and
  `answerChange()`: each records itself while a log is open. A call the player has no
  key for (`frame.showView`, `service.run`) is a `log.note` before it.
- A planted secret is given to `log.secret` before it is typed, and compared through the
  log.
- A bead comment quotes a log by its `target/tmp/test-logs/widget/…` path, never an
  absolute one.

The records are internal to the tests, not part of omaddons' contract; the header's
`format` versions them.
