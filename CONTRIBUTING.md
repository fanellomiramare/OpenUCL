# Contributing to OpenUCL

Thank you for considering a contribution! A few rules keep this project legally clean
and scientifically trustworthy.

## Contribution policy (important)

The ProUCL software ("ProUCL 5.2") is distributed with this notice:

> "ProUCL contains embedded licensed software. Any modification of the ProUCL source code
> may violate the embedded licensed software agreements and is expressly forbidden."

ProUCL also embeds licensed third-party components (charting and spreadsheet libraries).
Therefore, in this repository:

- **Statistical implementations** must never be derived from the ProUCL binaries — only
  from:
  - the public ProUCL **Technical Guide** and **User Guide** (works of the U.S. Federal
    Government, public domain) — https://www.epa.gov/land-research/proucl-software
  - peer-reviewed papers and standard statistical literature,
  - other open-source statistical libraries under compatible licenses.
- **UI/UX workflow** may be mapped from the running ProUCL application by direct
  observation (black-box: menus, dialogs, output sheets, save formats).
- **Never decompile, disassemble, or reverse-engineer** the ProUCL binaries (they embed
  licensed third-party components).
- **Never copy source code** from ProUCL or from projects that did.

If a contribution is based on the Technical Guide, reference the equation/section in a
comment (e.g. `// ProUCL Technical Guide 5.2, eq. 4-3`). That is the level of detail the
guide itself publishes.

## Numerical validation

Every statistical method must ship with unit tests. Where possible, expected values come
from the worked examples in the ProUCL Technical Guide / User Guide, or from independent
references (R, SciPy). Deterministic methods should reproduce ProUCL's published output
to display precision (4–6 significant digits). Bootstrap methods use reproducible seeds.

## Development workflow

1. Fork / branch from `main`.
2. These commands must pass; CI repeats them and runs the tests on Windows, macOS and Linux:
   ```sh
   cargo fmt --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --release --workspace
   ```
3. Keep `openucl-core` without dependencies and without access to files: pure computation,
   deterministic.
4. New dependencies must be pure Rust with a permissive license, so that every release
   stays a single executable.

Tests marked `ignored` read the example files installed with ProUCL, which are not in this
repository. To run them too:

```sh
PROUCL_DATA="C:/Program Files (x86)/ProUCL/Data" cargo test --release --workspace -- --include-ignored
```

## Reporting bugs

Please include: platform, OpenUCL version, a minimal input file, the command used,
and the full output. For numerical discrepancies with ProUCL, attach both outputs.
