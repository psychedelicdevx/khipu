use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use super::{Bucket, Outcome, Registry};
use crate::testing::{error, string};

fn allowed(remaining: f64) -> Outcome {
    Outcome {
        allowed: true,
        remaining,
        retry_after: 0.0,
    }
}

fn refused(retry_after: f64) -> Outcome {
    Outcome {
        allowed: false,
        remaining: 0.0,
        retry_after,
    }
}

#[test]
fn a_burst_passes_and_the_next_is_refused_until_a_token_refills() {
    let mut bucket = Bucket::new(2.0, 3.0, 0.0);
    assert_eq!(bucket.take(2.0, 3.0, 0.0), allowed(2.0));
    assert_eq!(bucket.take(2.0, 3.0, 0.0), allowed(1.0));
    assert_eq!(bucket.take(2.0, 3.0, 0.0), allowed(0.0));
    assert_eq!(bucket.take(2.0, 3.0, 0.0), refused(1.0));
    assert_eq!(bucket.take(2.0, 3.0, 0.25), refused(1.0));
    assert_eq!(bucket.take(2.0, 3.0, 0.5), allowed(0.0));
    assert_eq!(bucket.take(2.0, 3.0, 100.0), allowed(2.0));
}

#[test]
fn a_fractional_rate_waits_whole_seconds() {
    let mut bucket = Bucket::new(0.1, 1.0, 0.0);
    assert_eq!(bucket.take(0.1, 1.0, 0.0), allowed(0.0));
    assert_eq!(bucket.take(0.1, 1.0, 0.0), refused(10.0));
    assert_eq!(bucket.take(0.1, 1.0, 5.0), refused(5.0));
    assert_eq!(bucket.take(0.1, 1.0, 9.5), refused(1.0));
    assert_eq!(bucket.take(0.1, 1.0, 10.0), allowed(0.0));
    let mut slow = Bucket::new(0.25, 2.0, 0.0);
    slow.take(0.25, 2.0, 0.0);
    slow.take(0.25, 2.0, 0.0);
    assert_eq!(slow.take(0.25, 2.0, 0.0), refused(4.0));
}

#[test]
fn names_and_keys_are_separate_buckets() {
    let registry = Registry::new(4, 64);
    assert!(registry.take("a", "bc", 1.0, 1.0, 0.0).allowed);
    assert!(registry.take("ab", "c", 1.0, 1.0, 0.0).allowed);
    assert!(registry.take("a", "b", 1.0, 1.0, 0.0).allowed);
    assert!(!registry.take("a", "bc", 1.0, 1.0, 0.0).allowed);
    assert_eq!(registry.len(), 3);
}

#[test]
fn cycling_more_keys_than_the_bound_never_grows_past_it() {
    let registry = Registry::new(4, 16);
    for n in 0..10_000 {
        registry.take("login", &n.to_string(), 0.001, 5.0, f64::from(n) * 0.001);
        assert!(registry.len() <= 64);
    }
    assert!(registry.len() >= 32, "{}", registry.len());
    let fresh = Registry::new(1, 8);
    for n in 0..8 {
        fresh.take("api", &n.to_string(), 1000.0, 1.0, 0.0);
    }
    fresh.take("api", "late", 1000.0, 1.0, 1.0);
    assert_eq!(fresh.len(), 1);
}

#[test]
fn a_recent_key_survives_when_room_is_made() {
    let registry = Registry::new(1, 8);
    for n in 0..8 {
        registry.take("api", &n.to_string(), 0.001, 1.0, f64::from(n));
    }
    assert!(!registry.take("api", "7", 0.001, 1.0, 8.0).allowed);
    registry.take("api", "new", 0.001, 1.0, 9.0);
    assert!(registry.len() < 9);
    assert!(!registry.take("api", "7", 0.001, 1.0, 10.0).allowed);
}

#[test]
fn threads_on_one_key_never_pass_more_than_the_burst_and_the_refill() {
    let registry = Arc::new(Registry::new(super::SHARDS, super::PER_SHARD));
    let passed = Arc::new(AtomicUsize::new(0));
    let started = Instant::now();
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let registry = Arc::clone(&registry);
            let passed = Arc::clone(&passed);
            std::thread::spawn(move || {
                for _ in 0..20_000 {
                    let now = started.elapsed().as_secs_f64();
                    if registry.take("api", "127.0.0.1", 100.0, 50.0, now).allowed {
                        passed.fetch_add(1, Ordering::Relaxed);
                    }
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let most = 50.0 + started.elapsed().as_secs_f64() * 100.0;
    let passed = passed.load(Ordering::Relaxed) as f64;
    assert!(
        passed >= 50.0 && passed <= most,
        "{passed} passed, at most {most}"
    );
}

#[test]
fn check_answers_429_with_retry_after_and_the_limit_headers() {
    let out = string(
        "let request = Request { method: \"GET\", path: \"/\", query: \"\", query_params: {}, headers: {}, body: \"\", bytes: bytes([]), ip: \"198.51.100.4\" }\nlet first = Limit.check(request, \"unit_check\", 0.5, 2)\nlet second = Limit.check(request, \"unit_check\", 0.5, 2)\nlet third = Limit.check(request, \"unit_check\", 0.5, 2) ?? Response.text(\"allowed\")\nlet h = third.headers\n\"${first == none} ${second == none} ${third.status} ${h[\"retry-after\"]} ${h[\"x-ratelimit-limit\"]} ${h[\"x-ratelimit-remaining\"]} ${h[\"content-type\"]} ${third.body}\"",
    );
    assert_eq!(
        out,
        "true true 429 2 2 0 text/plain; charset=utf-8 too many requests, try again in 2 seconds"
    );
}

#[test]
fn allow_gives_the_remaining_tokens_and_headers_name_them() {
    let out = string(
        "let a = Limit.allow(\"unit_allow\", \"ada\", 1, 3)\nlet b = Limit.allow(\"unit_allow\", \"ada\", 1, 3)\nlet h = Limit.headers(b)\n\"${a.allowed} ${a.remaining} ${b.remaining} ${b.retry_after} ${h[\"x-ratelimit-limit\"]} ${h[\"x-ratelimit-remaining\"]}\"",
    );
    assert_eq!(out, "true 2 1 0 3 1");
}

#[test]
fn a_name_with_a_colon_is_refused_so_redis_keys_stay_unambiguous() {
    assert!(
        error("Limit.allow(\"api:login\", \"y\", 1, 5)")
            .message
            .contains("'name' should be a word without ':', such as \"login\", got 'api:login'")
    );
}

#[test]
fn a_rate_or_burst_too_far_out_for_whole_milliseconds_is_refused() {
    assert!(
        error("Limit.allow(\"x\", \"y\", 1 / Math.pow(10, 300), 5)")
            .message
            .contains("'rate' should refill 'burst' within 10000000000 seconds, got 0.000")
    );
    assert!(
        error("Limit.allow(\"x\", \"y\", 1, 10000000001)")
            .message
            .contains("'burst' should be at most 10000000000, got 10000000001")
    );
    let out = crate::testing::string(
        "let a = Limit.allow(\"unit_far\", \"y\", 1, 10000000000)\nlet b = Limit.allow(\"unit_far\", \"z\", 0.0000000001, 1)\nlet c = Limit.allow(\"unit_far\", \"z\", 0.0000000001, 1)\n\"${a.limit} ${b.allowed} ${c.retry_after}\"",
    );
    assert_eq!(out, "10000000000 true 10000000000");
}

#[test]
fn a_rate_or_burst_that_cannot_refill_is_refused() {
    assert!(
        error("Limit.allow(\"x\", \"y\", 0, 5)")
            .message
            .contains("'rate' should be tokens per second, more than 0, got 0")
    );
    assert!(
        error("Limit.allow(\"x\", \"y\", 1, 0.5)")
            .message
            .contains("'burst' should be at least 1, got 0.5")
    );
}

fn redis_text(pool: usize, args: &[&str]) -> String {
    let (name, rest) = args.split_first().unwrap();
    crate::db::redis_run(&[
        crate::value::Value::Number(pool as f64),
        crate::value::Value::str(name),
        crate::value::Value::list(
            rest.iter()
                .map(|arg| crate::value::Value::str(arg))
                .collect(),
        ),
        crate::value::Value::str("value"),
    ])
    .unwrap()
    .to_string()
}

#[test]
fn redis_out_of_reach_refuses_by_default_and_allows_when_told_to() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepting = std::thread::spawn(move || drop(listener.accept()));
    let (pool, _) =
        crate::db::pool::connect("redis", &format!("redis://127.0.0.1:{port}")).unwrap();
    accepting.join().unwrap();
    assert_eq!(
        super::shared_allow(pool, false, "unit_down", "ada", 1.0, 5.0),
        refused(1.0)
    );
    assert_eq!(
        super::shared_allow(pool, true, "unit_down", "ada", 1.0, 5.0),
        allowed(0.0)
    );
    crate::db::pool::release(pool);
}

#[test]
fn a_real_redis_keeps_the_bucket_in_one_script_with_a_ttl() {
    let Ok(url) = std::env::var("KHIPU_REDIS_URL") else {
        println!("skipped: set KHIPU_REDIS_URL to run against a real Redis");
        return;
    };
    let own = if url.contains('?') { "&" } else { "?" };
    let (pool, _) = crate::db::pool::connect("redis", &format!("{url}{own}")).unwrap();
    let name = format!("unit{}", std::process::id());
    let key = format!("limit:{name}:ada");
    redis_text(pool, &["DEL", &key]);
    let take = || super::remote(pool, &name, "ada", 0.5, 3.0).unwrap();
    assert_eq!(take(), allowed(2.0));
    assert_eq!(
        redis_text(pool, &["SCRIPT", "EXISTS", super::script_sha()]),
        "[1]"
    );
    assert_eq!(take(), allowed(1.0));
    assert_eq!(take(), allowed(0.0));
    assert_eq!(take(), refused(2.0));
    let ttl: f64 = redis_text(pool, &["PTTL", &key]).parse().unwrap();
    assert!(ttl > 5000.0 && ttl <= 6000.0, "{ttl}");
    let tokens: f64 = redis_text(pool, &["HGET", &key, "tokens"]).parse().unwrap();
    assert!(tokens < 1.0, "{tokens}");
    redis_text(pool, &["SCRIPT", "FLUSH"]);
    assert_eq!(take(), refused(2.0));
    assert_eq!(
        redis_text(pool, &["SCRIPT", "EXISTS", super::script_sha()]),
        "[1]"
    );
    redis_text(pool, &["DEL", &key]);
    let far = format!("limit:{name}:far");
    redis_text(pool, &["DEL", &far]);
    let slowest = 1.0 / super::LONGEST_WAIT;
    assert_eq!(
        super::remote(pool, &name, "far", slowest, 1.0).unwrap(),
        allowed(0.0)
    );
    assert_eq!(
        super::remote(pool, &name, "far", slowest, 1.0).unwrap(),
        refused(super::LONGEST_WAIT)
    );
    let ttl: f64 = redis_text(pool, &["PTTL", &far]).parse().unwrap();
    assert!(ttl > 9.9e12, "{ttl}");
    redis_text(pool, &["DEL", &far]);
    crate::db::pool::release(pool);
}

#[test]
fn an_ipv6_client_is_one_key_for_its_whole_64() {
    use super::address;
    assert_eq!(address("2001:db8:1:2:aaaa::1"), "2001:db8:1:2::/64");
    assert_eq!(address("2001:db8:1:2:ffff:1:2:3"), "2001:db8:1:2::/64");
    assert_eq!(address("::ffff:203.0.113.9"), "203.0.113.9");
    assert_eq!(address("203.0.113.9"), "203.0.113.9");
    assert_eq!(address(""), "");
}

#[test]
fn making_room_drops_the_buckets_nearest_to_full_first() {
    let registry = Registry::new(1, 8);
    for _ in 0..50 {
        registry.take("login", "victim", 1.0, 100.0, 0.0);
    }
    for n in 0..7 {
        for _ in 0..10 {
            registry.take("login", &n.to_string(), 1.0, 100.0, 0.5);
        }
    }
    registry.take("login", "new", 1.0, 100.0, 1.0);
    assert_eq!(
        registry.take("login", "victim", 1.0, 100.0, 1.0),
        allowed(50.0)
    );
}

#[test]
fn a_long_key_is_kept_as_its_hash() {
    use super::{LONGEST_KEY, bounded};
    let short = "x".repeat(LONGEST_KEY);
    assert_eq!(bounded(&short), short);
    let long = "x".repeat(1_000_000);
    let other = format!("{}y", "x".repeat(999_999));
    assert_eq!(bounded(&long).len(), "sha256:".len() + 64);
    assert!(bounded(&long).starts_with("sha256:"));
    assert_ne!(bounded(&long), bounded(&other));
    assert_eq!(bounded(&long), bounded(&long.clone()));
    let out = crate::testing::string(
        "let key = \"k\".repeat(5000)\nlet a = Limit.allow(\"unit_long\", key, 0.001, 1)\nlet b = Limit.allow(\"unit_long\", key, 0.001, 1)\n\"${a.allowed} ${b.allowed}\"",
    );
    assert_eq!(out, "true false");
}

#[test]
fn buckets_tied_at_the_cut_are_dropped_only_up_to_a_quarter() {
    let registry = Registry::new(1, 8);
    for n in 0..8 {
        registry.take("api", &n.to_string(), 1.0, 20.0, 0.0);
    }
    registry.take("api", "ninth", 1.0, 20.0, 0.0);
    assert_eq!(registry.len(), 7);
}

#[test]
fn a_flapping_redis_is_reported_at_most_once_a_second_and_its_last_state_is_never_lost() {
    let outages = super::Outages::new();
    assert!(!outages.report(false, 0.0));
    assert!(outages.report(true, 0.1));
    assert!(!outages.report(true, 0.2));
    assert!(!outages.report(false, 0.3));
    assert!(!outages.report(true, 0.4));
    assert!(!outages.report(false, 0.9));
    assert!(outages.report(false, 1.0));
    assert!(!outages.report(true, 1.5));
    assert!(!outages.report(true, 1.9));
    assert!(outages.report(true, 2.0));
    assert!(!outages.report(true, 30.0));
    let lines = (0..10_000)
        .filter(|n| outages.report(n % 2 == 0, 40.0 + f64::from(*n) * 0.0001))
        .count();
    assert_eq!(lines, 1);
}
