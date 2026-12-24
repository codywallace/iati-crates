# First answer from the public 0.3.0 release

Each line of each file is one run of [onboard.sh](../../../scripts/onboard.sh): the route, the release target, the seconds from an empty directory to a correct first answer, and the build the program reported. [The report](../../../docs/benchmarks.md#from-the-public-030-release) summarises them.

| Directory | Where it ran | Files |
| --- | --- | --- |
| `run-51401656301` | GitHub-hosted runners, [workflow run 51401656301](https://github.com/codywallace/iati-crates/actions/runs/51401656301) on 23 December 2026 | Four runners. The Windows job stopped before any download and left no file |
| `run-51403626807` | GitHub-hosted runners, [workflow run 51403626807](https://github.com/codywallace/iati-crates/actions/runs/51403626807) on 23 December 2026, with the corrected script | Five runners |
| `run-51482530484` | GitHub-hosted runners, [workflow run 51482530484](https://github.com/codywallace/iati-crates/actions/runs/51482530484) on 24 December 2026, from `main` with the corrected script | Five runners |
| `laptop` | An Apple silicon laptop with twelve cores, in use, on 23 December 2026 | One file |

The archive, pip and uvx routes were run three times in a row and `cargo install` once. On the laptop `cargo install` was run twice.
