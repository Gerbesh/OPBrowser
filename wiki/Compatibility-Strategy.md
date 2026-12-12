# Compatibility Strategy

OPBrowser does not treat one synthetic score as proof of compatibility. External conformance,
project regressions and product-level feature detection answer different questions.

Targets:

- HTML5test: product feature-detection target;
- Web Platform Tests: primary HTML/CSS/DOM/Web API conformance suite;
- TC39 Test262: ECMAScript conformance suite;
- project-owned regression tests: fast guardrails for bugs already understood.

Feature-detection tests must not be gamed by exposing non-functional APIs. A feature only counts
when its observable behavior exists.

## Current measurement

The latest recorded results are listed by suite.

- **WPT Static v1** matched 197/200 references on 12 December 2026. A separate
  run accepting upstream fuzzy tolerances matched 198/200. All three exact
  failures involve color. The previous run matched 194/200.
- **WPT Positioning v1** rose from 39/100 to 56/100. Fixes include table baselines,
  percentage arithmetic, explicit body margins and containing blocks across floats.
- **Test262 Parser v1** matched 2,000/2,000 syntax expectations including
  25 module inputs on 12 December 2026.
- **Test262 Runtime v1 and v2** passed 91/91 and 289/289. All three samples
  used the same pinned upstream revision and skipped zero entries.

The two remaining Rec.2020 cases use legacy color reference targets:
they remain **counted as failed** but are classified as known non-blocking
reference divergences against CSS Color 4 gamma 2.4. See
[Known Test Divergences](Known-Test-Divergences.md). The XYZ case is
accepted only in the opt-in source-authored fuzzy report.

Each number applies only to its named sample. The Test262 checkout needs
both test and harness folders. The runtime runner checks one mode per file.

Pinned upstream commits and manifests live under `compat/`. Run both local external measurements
with:

```powershell
.\tools\compatibility.ps1 `
  -ExternalOnly `
  -Test262Path C:\src\test262\test `
  -WptPath C:\src\wpt
```

The normal `.\tools\compatibility.ps1` command continues to run project-owned subsystem tests.

For a visual comparison of a failing WPT test/reference pair, use the opt-in diagnostic
BMP dump rather than guessing at the pixel difference:

```powershell
cargo run -p op_browser --bin wpt_probe -- `
  target\compat-wpt compat\wpt-positioning-v1.tsv `
  --dump-failures target\wpt-debug
```

It saves a pair of top-down BGRA BMPs per failure, named with their manifest row number,
with a bounded maximum of twelve pairs per invocation. The normal CI path does not
save these bitmaps, and enabling dumps does not change any metric.

## CI publication

GitHub Actions runs the pinned WPT/Test262 subsets separately from the normal Windows build.
Results are uploaded as artifacts. Successful pushes to `main` publish only badge endpoint JSON
and the summary to the `metrics` branch, which feeds the README badges. Pull requests do not
receive repository write permission for this publishing step.

CI rejects missing helpers, changed counts, failures and skips in the three
fully passing Test262 selections. WPT results retain their independent baselines.

## Expansion

WPT Static v1 stays frozen for historical comparability while Positioning v1 exposes the broader
layout gap. Additional static families should get separately versioned manifests rather than
inflating the old score. Test262 runtime scoring waits for the
runtime/harness and built-ins needed to execute it honestly. WPT testharness.js coverage waits for
DOM scripting and the required Web APIs. When a metric changes scope or sampling semantics, create
a new version instead of silently redefining the old percentage.

The detailed command contract, exact revisions and non-goals live in
[docs/COMPATIBILITY.md](https://github.com/Gerbesh/OPBrowser/blob/main/docs/COMPATIBILITY.md).
