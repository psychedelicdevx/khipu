use super::{Kind, Registry, buckets, labels, valid_name};
use crate::testing::{error, run};

#[test]
fn counters_add_gauges_set_and_the_text_is_prometheus_exposition() {
    let mut registry = Registry::default();
    let get = labels(&mut [("method", "GET")]).unwrap();
    registry
        .record(Kind::Counter, "jobs_total", "", 1.0)
        .unwrap();
    registry
        .record(Kind::Counter, "jobs_total", "", 2.5)
        .unwrap();
    registry
        .record(Kind::Counter, "hits_total", &get, 1.0)
        .unwrap();
    registry
        .record(Kind::Gauge, "queue_depth", "", 7.0)
        .unwrap();
    registry
        .record(Kind::Gauge, "queue_depth", "", 3.0)
        .unwrap();
    registry
        .record(Kind::Gauge, "temperature", "", -1.5)
        .unwrap();
    assert_eq!(
        registry.render(),
        "# TYPE hits_total counter\nhits_total{method=\"GET\"} 1\n# TYPE jobs_total counter\njobs_total 3.5\n# TYPE queue_depth gauge\nqueue_depth 3\n# TYPE temperature gauge\ntemperature -1.5\n"
    );
}

#[test]
fn label_sets_are_sorted_by_name_and_series_by_their_labels() {
    let mut registry = Registry::default();
    for (zone, host) in [("b", "y"), ("a", "z"), ("a", "x")] {
        let set = labels(&mut [("zone", zone), ("host", host)]).unwrap();
        registry.record(Kind::Counter, "up", &set, 1.0).unwrap();
    }
    assert_eq!(
        registry.render(),
        "# TYPE up counter\nup{host=\"x\",zone=\"a\"} 1\nup{host=\"y\",zone=\"b\"} 1\nup{host=\"z\",zone=\"a\"} 1\n"
    );
}

#[test]
fn quotes_backslashes_and_newlines_in_label_values_are_escaped() {
    assert_eq!(
        labels(&mut [("path", "a\"b\\c\nd")]).unwrap(),
        "path=\"a\\\"b\\\\c\\nd\""
    );
}

#[test]
fn a_histogram_counts_each_value_in_the_first_bucket_it_fits_and_renders_them_cumulative() {
    let mut registry = Registry::default();
    buckets("wait_seconds", vec![0.1, 1.0]).unwrap();
    for value in [0.1, 0.5, 1.0, 1.5, 100.0] {
        registry
            .record(Kind::Histogram, "wait_seconds", "", value)
            .unwrap();
    }
    assert_eq!(
        registry.render(),
        "# TYPE wait_seconds histogram\nwait_seconds_bucket{le=\"0.1\"} 1\nwait_seconds_bucket{le=\"1\"} 3\nwait_seconds_bucket{le=\"+Inf\"} 5\nwait_seconds_sum 103.1\nwait_seconds_count 5\n"
    );
}

#[test]
fn a_histogram_has_the_default_buckets_for_seconds_and_its_labels_before_le() {
    let mut registry = Registry::default();
    let set = labels(&mut [("route", "/a")]).unwrap();
    registry
        .record(Kind::Histogram, "took", &set, 0.003)
        .unwrap();
    let text = registry.render();
    let buckets: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("_bucket"))
        .collect();
    assert_eq!(buckets.len(), 12);
    assert_eq!(buckets[0], "took_bucket{route=\"/a\",le=\"0.005\"} 1");
    assert_eq!(buckets[10], "took_bucket{route=\"/a\",le=\"10\"} 1");
    assert_eq!(buckets[11], "took_bucket{route=\"/a\",le=\"+Inf\"} 1");
    assert!(text.ends_with("took_sum{route=\"/a\"} 0.003\ntook_count{route=\"/a\"} 1\n"));
}

#[test]
fn names_and_labels_follow_prometheus_rules() {
    for good in ["a", "_x", "ns:sub_total", "A9"] {
        assert!(valid_name(good), "{good}");
    }
    for bad in ["", "9a", "a-b", "a b", "é"] {
        assert!(!valid_name(bad), "{bad}");
    }
    assert_eq!(
        Registry::default()
            .record(Kind::Counter, "bad-name", "", 1.0)
            .unwrap_err(),
        "metric 'bad-name' should be letters, digits, underscores and colons, not starting with a digit"
    );
    for bad in ["__x", "a:b", "1a", ""] {
        assert_eq!(
            labels(&mut [(bad, "v")]).unwrap_err(),
            format!(
                "label '{bad}' should be letters, digits and underscores, not starting with a digit or two underscores"
            )
        );
    }
}

#[test]
fn a_metric_used_as_two_kinds_is_an_error_naming_both() {
    let mut registry = Registry::default();
    registry.record(Kind::Counter, "seen", "", 1.0).unwrap();
    assert_eq!(
        registry.record(Kind::Gauge, "seen", "", 1.0).unwrap_err(),
        "metric 'seen' is a counter, so it cannot be used as a gauge"
    );
    assert_eq!(
        registry
            .record(Kind::Histogram, "seen", "", 1.0)
            .unwrap_err(),
        "metric 'seen' is a counter, so it cannot be used as a histogram"
    );
}

#[test]
fn a_counter_only_goes_up_and_buckets_are_set_before_the_first_observation() {
    let mut registry = Registry::default();
    assert_eq!(
        registry.record(Kind::Counter, "c", "", -1.0).unwrap_err(),
        "metric 'c' is a counter, which only goes up, so it cannot add -1"
    );
    registry.record(Kind::Histogram, "h", "", 1.0).unwrap();
    assert_eq!(
        buckets("h", vec![1.0, 2.0]).unwrap_err(),
        "histogram 'h' has observations already, so its buckets are set before the first"
    );
    assert_eq!(
        buckets("g", vec![2.0, 1.0]).unwrap_err(),
        "buckets of 'g' should be finite numbers in increasing order, at least one"
    );
}

#[test]
fn a_histogram_refuses_a_label_called_le_but_not_a_value_that_reads_like_one() {
    assert_eq!(
        error("Metrics.observe(\"metrics_test_le\", { le: \"1\" }, 1)").message,
        "label 'le' is the bucket of histogram 'metrics_test_le', so give it another name"
    );
    let text = run("Metrics.observe(\"metrics_test_le\", { a: \"x,le=1\" }, 1)\nMetrics.render()")
        .unwrap()
        .unwrap()
        .to_string();
    assert!(
        text.contains("metrics_test_le_count{a=\"x,le=1\"} 1\n"),
        "{text}"
    );
    run("Metrics.counter(\"metrics_test_le_counter\", { le: \"1\" })").unwrap();
}

#[test]
fn the_module_checks_names_labels_and_kinds_from_a_program() {
    assert_eq!(
        error("Metrics.counter(\"metrics_test_two\", { code: 200 })").message,
        "label 'code' should be a string, got number"
    );
    assert_eq!(
        error("Metrics.counter(\"metrics test\", {})").message,
        "metric 'metrics test' should be letters, digits, underscores and colons, not starting with a digit"
    );
    assert_eq!(
        error("Metrics.counter(\"metrics_test_kinds\", {})\nMetrics.gauge(\"metrics_test_kinds\", {}, 1)").message,
        "metric 'metrics_test_kinds' is a counter, so it cannot be used as a gauge"
    );
    let text =
        run("Metrics.add(\"metrics_test_add\", { b: \"2\", a: \"1\" }, 2)\nMetrics.render()")
            .unwrap()
            .unwrap();
    assert!(
        text.to_string()
            .contains("metrics_test_add{a=\"1\",b=\"2\"} 2\n"),
        "{text}"
    );
}

#[test]
fn two_threads_incrementing_one_counter_lose_no_increment() {
    let threads: Vec<_> = (0..2)
        .map(|_| {
            std::thread::spawn(|| {
                for _ in 0..100_000 {
                    super::record(Kind::Counter, "metrics_test_threads", "", 1.0).unwrap();
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    assert!(
        super::render().contains("\nmetrics_test_threads 200000\n"),
        "{}",
        super::render()
    );
}

#[test]
fn the_server_labels_by_the_route_the_router_named_and_an_unknown_method_as_other() {
    super::started();
    super::set_route(&[crate::value::Value::str("/metrics_test/:id")]).unwrap();
    super::finished("GET", 200, 0.2);
    super::started();
    super::finished("BREW", 418, 0.002);
    let text = super::render();
    assert!(
        text.contains(
            "http_requests_total{method=\"GET\",route=\"/metrics_test/:id\",status=\"200\"} 1\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("http_requests_total{method=\"other\",route=\"other\",status=\"418\"} 1\n"),
        "{text}"
    );
    assert!(
        text.contains("http_request_duration_seconds_bucket{method=\"GET\",route=\"/metrics_test/:id\",le=\"0.25\"} 1\n"),
        "{text}"
    );
}

#[test]
fn the_metrics_path_is_one_path_given_once() {
    assert_eq!(
        error("Metrics.expose(\"metrics\")").message,
        "Metrics.expose needs a path starting with '/' and without a query, got 'metrics'"
    );
    run("Metrics.expose(\"/metrics_test\")\nMetrics.expose(\"/metrics_test\")").unwrap();
    assert!(super::exposed("/metrics_test") && !super::exposed("/metrics"));
    assert_eq!(
        error("Metrics.expose(\"/other\")").message,
        "Metrics.expose was given '/metrics_test' already, so it cannot also answer '/other'"
    );
}

#[test]
fn the_servers_own_metrics_are_refused_from_a_program_but_its_buckets_may_be_set() {
    for (call, name) in [
        (
            "Metrics.gauge(\"http_requests_in_flight\", {}, 7)",
            "http_requests_in_flight",
        ),
        (
            "Metrics.counter(\"http_requests_in_flight\", {})",
            "http_requests_in_flight",
        ),
        (
            "Metrics.counter(\"http_requests_total\", {})",
            "http_requests_total",
        ),
        (
            "Metrics.observe(\"http_request_duration_seconds\", {}, 1)",
            "http_request_duration_seconds",
        ),
        (
            "Metrics.buckets(\"http_requests_total\", [1])",
            "http_requests_total",
        ),
    ] {
        assert_eq!(
            error(call).message,
            format!("metric '{name}' is one the server records itself, so give it another name")
        );
    }
    run("Metrics.buckets(\"http_request_duration_seconds\", [0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1, 2.5, 5, 10])").unwrap();
}

#[test]
fn an_error_in_the_servers_own_recording_is_reported_once() {
    super::reported(Ok(()));
    assert!(!super::FAILED.load(std::sync::atomic::Ordering::Relaxed));
    super::reported(Err(
        "metric 'x' is a counter, so it cannot be used as a gauge".to_string(),
    ));
    assert!(super::FAILED.load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn a_thread_takes_over_the_counters_of_one_that_ended() {
    let shards = || super::lock(&super::SHARDS).len();
    let count = || super::SHARD.with(|shard| std::sync::Arc::as_ptr(shard) as usize);
    let first = std::thread::spawn(count).join().unwrap();
    let before = shards();
    let mut later = Vec::new();
    for _ in 0..50 {
        later.push(std::thread::spawn(count).join().unwrap());
    }
    assert!(shards() < before + 50, "{first} {later:?}");
}
