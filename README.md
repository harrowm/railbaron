# railbaron

![tests](https://raw.githubusercontent.com/harrowm/railbaron/main/badges/tests.svg)
![coverage](https://raw.githubusercontent.com/harrowm/railbaron/main/badges/coverage.svg)

A historically grounded railway management game: commodity chains (sheep, wool, cloth; coal and iron,
steel), track, signals and sidings, locomotives that feel the grade and the load, and rival companies run
by an AI. Two scenarios: **England** and **USA**, 1830 to 1960.

The engine (`rail-core`) is deterministic and integer-only, with no graphics, so it can sit behind any
front end. The first front end will be a terminal game. Licence MIT OR Apache-2.0; clean room (see `plan.md`).

**Status:** early development; see the milestone table in `plan.md`. There is no playable game yet.

```sh
cargo test --workspace
```

See `plan.md` for the design and milestones, `docs/decisions.md` for decisions made along the way.
