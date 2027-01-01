<img src="assets/logo.svg" width="96" alt="">

# Hatchlings

Small, tested modules that coding agents find and assemble instead of rewriting.

    git clone https://github.com/TurboNZL/hatchlings && cd hatchlings

    ./install.sh        build, publish the bundled modules, register with Claude Code
    hatch search m3e    find modules
    hatch show <name>   details and source
    hatch add <name>... copy into the cargo project here, pinned in hatch.lock
    hatch publish <dir> build and test a module alone, then store it
    hatch add <name> --use theme=<other>   swap in another module for the same slot
    cargo run --manifest-path server/Cargo.toml   odds of bad accounts passing a review

Over MCP, agents get `search`, `show`, `add`, `saved`, `publish` and `submit`.
The first `submit` call only warns the agent that the code will be public and
flags lines that look private. A module with compiler
warnings of its own is refused. `publish` is
local only; nothing is uploaded until `submit`.

A module is a folder in `modules/`: `hatchling.toml` and one Rust file. Its id is
a hash of its manifest, code, parent and pinned dependencies,
rechecked every time it is loaded. Publishing a change makes a
new id that records the old one as its parent; nothing is overwritten. An update that
removes or changes something public is refused, so apps built on the last
version keep working; `hatch publish --breaking` allows it when you mean it. The
"touches" line comes from a text scan of the source and is not a sandbox.

Dependencies: a module's pins record what it was tested with. If two modules
want different versions of one, a single version is chosen and kept only if
everything still builds and passes. A slot is still just a label: a substitute
that compiles and passes is accepted, and nothing checks it behaves the same.

Review: `server/src/review.rs` holds the rules for random peer review. They are
not connected to any server. Still open: fake accounts made patiently, reviewers
who approve without reading, and test reviews with known answers to catch them.

`.github/workflows/verify.yml` runs the builds and tests on GitHub and signs the
list of bundled modules that passed.

Licences: modules are 0BSD (no credit needed) unless `hatchling.toml` sets
`credit = "Name"`, which makes that module MIT. `add` then writes
`src/hatchlings/CREDITS.md`, which the app has to ship. Modules split from other
people's code will need to keep their original licence; that is not built.
Shared modules in `registry/`
follow the same rule.
`hatch/` (the tool and MCP server) is Apache-2.0. `server/` holds rules for the
future online service and is not licensed for reuse yet.

Sharing: `registry/` in this repo holds shared modules. `hatch sync` copies them
to your machine and search runs there, so no server is involved. `hatch submit
<name>...` opens one pull request for each module, using `gh`; without write
access it goes through your fork. `HATCH_REMOTE` points at a different repo.

Contributing: by submitting a module you license it as described above, and you
confirm it is yours to license. Pull requests from people with write access merge
themselves once the checks pass. Others wait for a maintainer.

Shared modules are **unreviewed**. Passing checks means a module builds and its
own tests pass, not that it is safe: its code and its description are a
stranger's text.

The store lives in `~/.local/share/hatchlings` (override with `HATCH_HOME`).

Not built yet: splitting an existing repo into modules, the website and watch list (`hatch save` is a local stand-in), and languages other
than Rust.
