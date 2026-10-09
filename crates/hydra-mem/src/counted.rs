//! The counting, in a measuring build: every allocation carries the group
//! it was made in (`tracking_allocator`), a group per part per thread, and
//! each group's live bytes are added up here as allocations come and go.

use std::cell::{Cell, RefCell};
use std::pin::Pin;
use std::sync::atomic::{AtomicIsize, AtomicU8, Ordering};
use std::sync::{Mutex, PoisonError};
use std::task::{Context, Poll};

use tracking_allocator::{
    AllocationGroupId, AllocationGroupToken, AllocationRegistry, AllocationTracker, Allocator,
};

use super::Part;

#[global_allocator]
static ALLOCATOR: Allocator<std::alloc::System> = Allocator::system();

/// How many groups are counted: a group per part per thread that marks it,
/// numbered from 2 as they are made (1 is everything outside a part). One
/// past this is counted as other.
const GROUPS: usize = 4096;

/// What each group holds now, in bytes, by its number.
static LIVE: [AtomicIsize; GROUPS] = [const { AtomicIsize::new(0) }; GROUPS];

/// Each group's part, as its place in [`Part::ALL`] plus one; 0 for none.
static PART_OF: [AtomicU8; GROUPS] = [const { AtomicU8::new(0) }; GROUPS];

/// How many places *other* is split into by thread name: the names first
/// seen, then one for every name past them (`more`). One past these is what
/// threads let go of that a thread of another name made.
const NAMES: usize = 24;

/// What threads of each name made outside every part, less what threads
/// of the same name let go of: *other*, by the threads Hydra did not start.
static BY_NAME: [AtomicIsize; NAMES + 1] = [const { AtomicIsize::new(0) }; NAMES + 1];

/// The names, by their place in [`BY_NAME`]: a thread's name up to its
/// first space, so `body wolf` and `body troll` are both `body`.
static NAMED: Mutex<Vec<String>> = Mutex::new(Vec::new());

thread_local! {
    /// This thread's place in [`BY_NAME`]; `u8::MAX` until it first makes
    /// memory outside every part.
    static NAMED_AS: Cell<u8> = const { Cell::new(u8::MAX) };
}

/// This thread's place in [`BY_NAME`], its name looked up the first time.
fn named_as() -> usize {
    let at = NAMED_AS.try_with(Cell::get).unwrap_or(u8::MAX);
    if at != u8::MAX {
        return usize::from(at);
    }
    let current = std::thread::current();
    let name = current
        .name()
        .map_or("unnamed", |name| name.split(' ').next().unwrap_or(name));
    let mut named = NAMED.lock().unwrap_or_else(PoisonError::into_inner);
    let at = match named.iter().position(|seen| seen == name) {
        Some(at) => at,
        None if named.len() < NAMES - 1 => {
            named.push(name.to_owned());
            named.len() - 1
        }
        None => NAMES - 1,
    };
    let _ = NAMED_AS.try_with(|place| place.set(u8::try_from(at).unwrap_or(u8::MAX - 1)));
    at
}

/// Adds each allocation to its group's count and takes each freeing away
/// from the group that made it. It allocates nothing itself.
struct Counter;

impl AllocationTracker for Counter {
    fn allocated(&self, _addr: usize, _object: usize, wrapped: usize, group: AllocationGroupId) {
        let bytes = isize::try_from(wrapped).unwrap_or(isize::MAX);
        if let Some(live) = LIVE.get(group.as_usize().get()) {
            live.fetch_add(bytes, Ordering::Relaxed);
        }
        if group == AllocationGroupId::ROOT
            && let Some(by) = BY_NAME.get(named_as())
        {
            by.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    fn deallocated(
        &self,
        _addr: usize,
        _object: usize,
        wrapped: usize,
        source: AllocationGroupId,
        _current: AllocationGroupId,
    ) {
        let bytes = isize::try_from(wrapped).unwrap_or(isize::MAX);
        if let Some(live) = LIVE.get(source.as_usize().get()) {
            live.fetch_sub(bytes, Ordering::Relaxed);
        }
        if source == AllocationGroupId::ROOT {
            // Let go of by a thread that never made memory outside a part:
            // counted apart, as no name of its own can be told here.
            let at = match NAMED_AS.try_with(Cell::get).unwrap_or(u8::MAX) {
                u8::MAX => NAMES,
                at => usize::from(at),
            };
            if let Some(by) = BY_NAME.get(at) {
                by.fetch_sub(bytes, Ordering::Relaxed);
            }
        }
    }
}

thread_local! {
    /// This thread's group for each part, made the first time it marks it.
    static GROUP: [RefCell<Option<AllocationGroupToken>>; Part::ALL.len()] =
        const { [const { RefCell::new(None) }; Part::ALL.len()] };
}

/// Start counting: allocations from now are counted.
pub fn start() {
    let _ = AllocationRegistry::set_global_tracker(Counter);
    AllocationRegistry::enable_tracking();
}

/// Run `run` as `part`'s: what it allocates is counted as `part`'s for as
/// long as it is held, wherever it is let go of. Marked inside itself, a
/// part runs as it already is.
pub fn part<R>(part: Part, run: impl FnOnce() -> R) -> R {
    let at = place(part);
    GROUP.with(|groups| {
        let Ok(mut group) = groups[at].try_borrow_mut() else {
            return run();
        };
        if group.is_none() {
            *group = made(at);
        }
        match group.as_mut() {
            Some(token) => {
                let _entered = token.enter();
                run()
            }
            None => run(),
        }
    })
}

/// What this thread makes outside every other part counted as `part`'s,
/// for as long as it runs: for a thread whose start Hydra is told of but
/// does not run itself, as the runtime's are.
pub fn thread(part: Part) {
    if let Some(mut token) = made(place(part)) {
        // Left entered for the thread's life: other parts are entered over
        // it, and it is what they return to. The token itself holds only
        // the group's number.
        std::mem::forget(token.enter());
    }
}

/// The task `run` as `part`'s: each time it runs, on whichever thread runs
/// it, it is marked as `part`'s.
pub fn task<F: Future>(part: Part, run: F) -> Task<F> {
    Task {
        part,
        run: Box::pin(run),
    }
}

/// A task marked as one part's each time it runs ([`task`]).
pub struct Task<F> {
    part: Part,
    run: Pin<Box<F>>,
}

impl<F: Future> Future for Task<F> {
    type Output = F::Output;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<F::Output> {
        let this = self.get_mut();
        let run = this.run.as_mut();
        part(this.part, || run.poll(context))
    }
}

/// `part`'s place in [`Part::ALL`].
fn place(part: Part) -> usize {
    Part::ALL.iter().position(|each| *each == part).unwrap_or(0)
}

/// A new group for the part at `at`, its part written down; `None` when no
/// more can be made.
fn made(at: usize) -> Option<AllocationGroupToken> {
    let token = AllocationGroupToken::register()?;
    if let (Some(slot), Ok(part)) = (
        PART_OF.get(token.id().as_usize().get()),
        u8::try_from(at + 1),
    ) {
        slot.store(part, Ordering::Relaxed);
    }
    Some(token)
}

/// What each part holds now, and everything else counted, split by the
/// names of the threads that made it: `game text 120 MB, combat 840 MB,
/// ..., other 600 MB (body 550 MB, unnamed 50 MB)`.
#[must_use]
pub fn held() -> Option<String> {
    let mut parts = [0_isize; Part::ALL.len()];
    let mut other = 0_isize;
    for (live, part) in LIVE.iter().zip(PART_OF.iter()) {
        let bytes = live.load(Ordering::Relaxed);
        match usize::from(part.load(Ordering::Relaxed)) {
            0 => other += bytes,
            at => {
                if let Some(held) = parts.get_mut(at - 1) {
                    *held += bytes;
                }
            }
        }
    }
    let mb = |bytes: isize| bytes / (1024 * 1024);
    let mut said: Vec<String> = Part::ALL
        .iter()
        .zip(parts)
        .map(|(part, bytes)| format!("{} {} MB", part.said(), mb(bytes)))
        .collect();
    let named = NAMED.lock().unwrap_or_else(PoisonError::into_inner);
    let by_name: Vec<String> = BY_NAME
        .iter()
        .enumerate()
        .map(|(at, by)| (at, mb(by.load(Ordering::Relaxed))))
        .filter(|(_, held)| *held != 0)
        .map(|(at, held)| {
            let name = match at {
                NAMES => "let go of by another thread",
                at if at == NAMES - 1 => "more",
                at => named.get(at).map_or("unnamed", String::as_str),
            };
            format!("{name} {held} MB")
        })
        .collect();
    said.push(format!("other {} MB ({})", mb(other), by_name.join(", ")));
    Some(said.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a part allocates is counted as its own while it is held, and
    /// not once it is let go of.
    #[test]
    fn a_parts_allocations_are_counted_while_held() {
        start();
        let before = held_by(Part::Doll);
        let kept = part(Part::Doll, || vec![0_u8; 8 * 1024 * 1024]);
        assert!(held_by(Part::Doll) >= before + 8 * 1024 * 1024);
        drop(kept);
        assert!(held_by(Part::Doll) < before + 1024 * 1024);
    }

    /// A part marked inside another counts as its own.
    #[test]
    fn a_part_inside_another_counts_as_its_own() {
        start();
        let combat = held_by(Part::Combat);
        let kept = part(Part::GameText, || {
            part(Part::Combat, || vec![0_u8; 4 * 1024 * 1024])
        });
        assert!(held_by(Part::Combat) >= combat + 4 * 1024 * 1024);
        drop(kept);
    }

    /// What a task allocates as it runs is counted as its part's.
    #[test]
    fn a_tasks_allocations_are_counted_as_its_parts() {
        start();
        let before = held_by(Part::Lich);
        let kept = poll_once(task(Part::Lich, async { vec![0_u8; 4 * 1024 * 1024] }));
        assert!(held_by(Part::Lich) >= before + 4 * 1024 * 1024);
        drop(kept);
    }

    /// A thread's own part counts what it makes outside every other part,
    /// and a part marked on it still counts as its own.
    #[test]
    fn a_threads_own_part_is_under_every_other() {
        start();
        let (own, map) = std::thread::spawn(|| {
            thread(Part::Background);
            let own = vec![0_u8; 4 * 1024 * 1024];
            let map = part(Part::Map, || vec![0_u8; 2 * 1024 * 1024]);
            (own, map)
        })
        .join()
        .unwrap_or_default();
        assert!(held_by(Part::Background) >= 4 * 1024 * 1024);
        assert!(held_by(Part::Map) >= 2 * 1024 * 1024);
        drop((own, map));
    }

    /// What a thread outside every part makes is told by its name.
    #[test]
    fn other_is_told_by_the_name_of_the_thread_that_made_it() {
        start();
        let kept = std::thread::Builder::new()
            .name("body wolf".to_owned())
            .spawn(|| vec![0_u8; 4 * 1024 * 1024])
            .and_then(|made| made.join().map_err(|_| std::io::Error::other("panicked")))
            .unwrap_or_default();
        let said = held().unwrap_or_default();
        assert!(
            said.contains("(body ") || said.contains(", body "),
            "{said}"
        );
        drop(kept);
    }

    /// `run` polled once, as it is ready at once.
    fn poll_once<F: Future>(run: F) -> Option<F::Output> {
        let mut run = Box::pin(run);
        match run
            .as_mut()
            .poll(&mut Context::from_waker(std::task::Waker::noop()))
        {
            Poll::Ready(output) => Some(output),
            Poll::Pending => None,
        }
    }

    fn held_by(part: Part) -> isize {
        let at = place(part) + 1;
        LIVE.iter()
            .zip(PART_OF.iter())
            .filter(|(_, of)| usize::from(of.load(Ordering::Relaxed)) == at)
            .map(|(live, _)| live.load(Ordering::Relaxed))
            .sum()
    }
}
