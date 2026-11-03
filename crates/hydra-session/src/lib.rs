//! One character as a supervised actor: its connection, parser and game
//! state, a command queue, events for frontends, and reconnect with backoff.

pub mod actor;
pub mod alias;
pub mod ask;
pub mod behaviour;
pub mod bestiary;
pub mod brief;
pub mod character_store;
pub mod chunk_kinds;
pub mod claimant;
pub mod command;
pub mod event;
pub mod lich;
pub mod lifecycle;
pub mod lookout_seed;
pub mod menu_store;
pub mod notes;
pub mod notice;
pub mod player_log;
mod queue;
mod saves;
pub mod settings_store;
pub mod shots;
pub mod steps;
pub mod store;
pub mod stream_rules;
pub mod supervisor;

pub use actor::{EndReason, Session, SessionActor, SessionEnd};
pub use ask::{Listener, Lost, Reply};
pub use command::{Farewell, Origin, Outcome, SessionHandle, Snapshot, Taker};
pub use event::Event;
pub use lifecycle::{Generation, State};
pub use notice::{Notice, NoticeKind};
pub use player_log::{LogLine, PlayerLog};
pub use supervisor::{
    ConnectError, Connector, LONG_LIVED, MAX_UNATTENDED_LOSSES, Retryability, STABLE_CONNECTION,
    StoppedBecause, SupervisedEnd, SupervisedSession, backoff,
};
