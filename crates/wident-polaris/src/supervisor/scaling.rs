//! How many processes a pool should run, from how its queues look.

use std::time::{Duration, Instant};

use crate::fleet::Pool;

/// The least time between two changes to a pool's size.
pub const COOLDOWN: Duration = Duration::from_secs(15);

/// How long a pool's queues stay empty before it shrinks by one process.
pub const IDLE_BEFORE_SHRINK: Duration = Duration::from_secs(120);

/// What waits on a pool's queues.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Load {
    pub pending: u64,
    /// How long the oldest pending job has waited, when the backend knows.
    pub wait_seconds: Option<u64>,
}

/// What a pool's size depends on besides its load.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pace {
    pub last_change: Option<Instant>,
    pub idle_since: Option<Instant>,
}

/// The number of processes the pool should run now.
///
/// A pool grows by one while its oldest job has waited `scale_after_wait` seconds, or, when the
/// backend cannot tell the wait, while more jobs wait than four rounds of its processes take. It
/// shrinks by one after its queues stay empty for two minutes. It changes at most once every
/// fifteen seconds, and never past its bounds. With no load known, it holds.
pub fn desired(pool: &Pool, current: u16, load: Option<Load>, pace: &mut Pace, now: Instant) -> u16 {
    let current = current.clamp(pool.min_processes, pool.max_processes);
    let Some(load) = load else {
        return current;
    };

    if load.pending == 0 {
        pace.idle_since.get_or_insert(now);
    } else {
        pace.idle_since = None;
    }

    if pace.last_change.is_some_and(|at| now.duration_since(at) < COOLDOWN) {
        return current;
    }

    let capacity = u64::from(pool.concurrency) * u64::from(current);
    let backed_up = match load.wait_seconds {
        Some(wait) => wait >= pool.scale_after_wait,
        None => load.pending > capacity * 4,
    };
    let idle_long = pace
        .idle_since
        .is_some_and(|since| now.duration_since(since) >= IDLE_BEFORE_SHRINK);

    let next = if backed_up && current < pool.max_processes {
        current + 1
    } else if idle_long && current > pool.min_processes {
        pace.idle_since = Some(now);
        current - 1
    } else {
        current
    };

    if next != current {
        pace.last_change = Some(now);
    }

    next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(min: u16, max: u16) -> Pool {
        Pool {
            name: "default".to_owned(),
            connection: None,
            queues: Vec::new(),
            concurrency: 2,
            min_processes: min,
            max_processes: max,
            max_jobs: None,
            max_time: None,
            memory: None,
            timeout: None,
            tries: None,
            scale_after_wait: 30,
            stop_timeout: 300,
        }
    }

    fn load(pending: u64, wait: Option<u64>) -> Option<Load> {
        Some(Load {
            pending,
            wait_seconds: wait,
        })
    }

    #[test]
    fn grows_while_jobs_wait_long_then_shrinks_once_idle() {
        let pool = pool(1, 3);
        let mut pace = Pace::default();
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);

        assert_eq!(
            desired(&pool, 1, load(5, Some(10)), &mut pace, at(0)),
            1,
            "a short wait is fine"
        );
        assert_eq!(desired(&pool, 1, load(50, Some(45)), &mut pace, at(1)), 2);
        assert_eq!(
            desired(&pool, 2, load(50, Some(60)), &mut pace, at(5)),
            2,
            "cooling down"
        );
        assert_eq!(desired(&pool, 2, load(50, Some(60)), &mut pace, at(20)), 3);
        assert_eq!(
            desired(&pool, 3, load(50, Some(90)), &mut pace, at(40)),
            3,
            "at the bound"
        );

        assert_eq!(desired(&pool, 3, load(0, None), &mut pace, at(60)), 3, "just emptied");
        assert_eq!(desired(&pool, 3, load(0, None), &mut pace, at(190)), 2);
        assert_eq!(
            desired(&pool, 2, load(0, None), &mut pace, at(250)),
            2,
            "idle again from the last shrink"
        );
        assert_eq!(desired(&pool, 2, load(0, None), &mut pace, at(320)), 1);
        assert_eq!(desired(&pool, 1, load(0, None), &mut pace, at(900)), 1, "at the floor");
    }

    #[test]
    fn counts_pending_jobs_when_the_backend_cannot_tell_the_wait() {
        let pool = pool(1, 2);

        assert_eq!(
            desired(&pool, 1, load(8, None), &mut Pace::default(), Instant::now()),
            1
        );
        assert_eq!(
            desired(&pool, 1, load(9, None), &mut Pace::default(), Instant::now()),
            2
        );
    }

    #[test]
    fn holds_a_fixed_pool_and_an_unknown_load() {
        assert_eq!(
            desired(
                &pool(2, 2),
                2,
                load(1000, Some(999)),
                &mut Pace::default(),
                Instant::now()
            ),
            2
        );
        assert_eq!(desired(&pool(1, 3), 2, None, &mut Pace::default(), Instant::now()), 2);
    }
}
