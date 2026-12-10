// SPDX-License-Identifier: Apache-2.0
//! How much may be on its way to one end of the pipe to a Linux guest before
//! that end says it has taken it (ADR-0010 §2).

use std::sync::Mutex;

use tokio::sync::Notify;

pub(super) const WINDOW: usize = 256 << 10;

/// What is taken is told once it comes to this much: less than a window, so
/// that a sender with none left is always told of more.
pub(super) const TOLD_AT: usize = WINDOW / 4;

/// The sender's side: what is left of the window.
pub(super) struct Room {
    left: Mutex<Option<usize>>,
    changed: Notify,
}

impl Room {
    pub(super) fn new() -> Room {
        Room { left: Mutex::new(Some(WINDOW)), changed: Notify::new() }
    }

    /// Waits for room and takes at most `most` of it. `None` once closed.
    pub(super) async fn take(&self, most: usize) -> Option<usize> {
        loop {
            let changed = self.changed.notified();
            {
                let mut left = self.left.lock().ok()?;
                let room = left.as_mut()?;
                if *room > 0 {
                    let taken = most.min(*room);
                    *room -= taken;
                    return Some(taken);
                }
            }
            changed.await;
        }
    }

    /// The other end took this much. It cannot say it took more than a
    /// window holds.
    pub(super) fn give(&self, taken: usize) {
        if let Ok(mut left) = self.left.lock() {
            if let Some(room) = left.as_mut() {
                *room = room.saturating_add(taken).min(WINDOW);
            }
        }
        self.changed.notify_one();
    }

    pub(super) fn is_closed(&self) -> bool {
        self.left.lock().map_or(true, |left| left.is_none())
    }

    pub(super) fn close(&self) {
        if let Ok(mut left) = self.left.lock() {
            *left = None;
        }
        self.changed.notify_one();
    }
}

/// The receiver's side: what has come and has not been told as taken.
#[derive(Default)]
pub(super) struct Held(Mutex<(usize, usize)>);

impl Held {
    /// `false` when the sender went past its window.
    pub(super) fn came(&self, size: usize) -> bool {
        let Ok(mut held) = self.0.lock() else { return false };
        held.0 += size;
        held.0 <= WINDOW
    }

    /// `size` was taken. How much to tell the sender of, if it is time to.
    pub(super) fn took(&self, size: usize) -> Option<u32> {
        let mut held = self.0.lock().ok()?;
        held.1 += size;
        if held.1 < TOLD_AT {
            return None;
        }
        let told = std::mem::take(&mut held.1);
        held.0 = held.0.saturating_sub(told);
        u32::try_from(told).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    fn now<T>(future: impl Future<Output = T>) -> Option<T> {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => Some(value),
            Poll::Pending => None,
        }
    }

    #[test]
    fn a_sender_stops_at_its_window_and_goes_on_when_told() {
        let room = Room::new();
        assert_eq!(now(room.take(WINDOW - 1)), Some(Some(WINDOW - 1)));
        assert_eq!(now(room.take(100)), Some(Some(1)));
        assert_eq!(now(room.take(100)), None);
        room.give(10);
        assert_eq!(now(room.take(100)), Some(Some(10)));
        let mut waiting = pin!(room.take(100));
        let mut context = Context::from_waker(Waker::noop());
        assert!(waiting.as_mut().poll(&mut context).is_pending());
        room.give(usize::MAX);
        assert_eq!(waiting.as_mut().poll(&mut context), Poll::Ready(Some(100)));
        assert_eq!(now(room.take(usize::MAX)), Some(Some(WINDOW - 100)));
        room.close();
        room.give(5);
        assert!(room.is_closed());
        assert_eq!(now(room.take(1)), Some(None));
    }

    #[test]
    fn a_receiver_tells_before_the_sender_runs_out_and_sees_one_that_goes_past() {
        let held = Held::default();
        assert!(held.came(WINDOW));
        assert_eq!(held.took(TOLD_AT - 1), None);
        assert_eq!(held.took(1), Some(TOLD_AT as u32));
        assert!(held.came(TOLD_AT));
        assert!(!held.came(1));
    }
}
