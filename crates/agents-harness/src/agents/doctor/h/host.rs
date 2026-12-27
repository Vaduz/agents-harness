//! What the H items share: how `--with-ai` is run, whether a host CLI can be used, the launch of a host in a temporary repository, and
//! the reading of the output stream.
//!
//! The children are split by what changes together. `with_ai` is the flag, the items asked for, the lock and the count of launches, `ready` is
//! whether `claude` and `codex` can be started and are logged in, `launch` is one launch (the variables it keeps, the wait, the result), and
//! `stream` is the reading of the stream of JSON that a launch writes.
//!
//! Nothing here reads t/, c/, or gh/ (→ docs/decisions/doctor.md#doctor-の共有の小道具は-common-に置き-c-群t-群gh-群は互いを読まない).

pub mod launch;
pub mod ready;
pub mod stream;
pub mod with_ai;
