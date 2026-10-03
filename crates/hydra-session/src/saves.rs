//! The files the actor writes, written off its task.
//!
//! Blueprint: Cena's `cena-session/src/actor/saves.rs`. A save is a read, a
//! write, a sync and a rename: milliseconds on a quiet disk, far more on a
//! busy one, and the actor holds the game's socket. So each is a blocking
//! job on tokio's blocking pool.
//!
//! **One after another, in the order asked**: the five-minute save still
//! running when the connection ends must not land after the final one and
//! put older facts over newer. What a job has to say comes back to the
//! actor for its log.

use std::sync::mpsc;

use tokio::task::JoinHandle;

/// The actor's saves, made off its task in the order asked.
#[derive(Debug)]
pub(crate) struct Saves {
    /// The last save asked for; each waits for the one before it.
    last: Option<JoinHandle<()>>,
    tell: mpsc::Sender<String>,
    told: mpsc::Receiver<String>,
}

impl Default for Saves {
    fn default() -> Self {
        let (tell, told) = mpsc::channel();
        Self {
            last: None,
            tell,
            told,
        }
    }
}

impl Saves {
    /// Make `write` once every save asked for before it is made. What it
    /// returns is a line for the log.
    pub(crate) fn queue(&mut self, write: impl FnOnce() -> Option<String> + Send + 'static) {
        let earlier = self.last.take();
        let tell = self.tell.clone();
        self.last = Some(tokio::spawn(async move {
            if let Some(earlier) = earlier {
                let _ = earlier.await;
            }
            if let Ok(Some(line)) = tokio::task::spawn_blocking(write).await {
                let _ = tell.send(line);
            }
        }));
    }

    /// What the saves made so far have to say.
    pub(crate) fn heard(&self) -> Vec<String> {
        self.told.try_iter().collect()
    }

    /// Wait until every save asked for is made: the connection is ending.
    pub(crate) async fn finish(&mut self) {
        if let Some(last) = self.last.take() {
            let _ = last.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::Saves;

    /// A slow save asked for first is still made first.
    #[tokio::test(flavor = "current_thread")]
    async fn saves_are_made_in_the_order_asked_and_waited_for() {
        let mut saves = Saves::default();
        let made = Arc::new(Mutex::new(Vec::new()));
        let first = Arc::clone(&made);
        saves.queue(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            first.lock().map(|mut made| made.push(1)).ok();
            Some("first".to_owned())
        });
        let second = Arc::clone(&made);
        saves.queue(move || {
            second.lock().map(|mut made| made.push(2)).ok();
            None
        });
        saves.finish().await;
        assert_eq!(made.lock().map(|made| made.clone()).ok(), Some(vec![1, 2]));
        assert_eq!(saves.heard(), ["first"], "only what a save said is heard");
    }
}
