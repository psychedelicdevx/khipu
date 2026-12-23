# Metrics

`Metrics` counts things in memory, for a monitoring system such as Prometheus to collect. A name with a set of labels is a series, and each one is kept until the program ends, so a label should have few values: a shop or a status, never a user or an order number.

These errors belong to all four functions that record:

| Case | Error |
|---|---|
| a name with a space or another character it may not have | `metric 'a b' should be letters, digits, underscores and colons, not starting with a digit` |
| the same for a label | `label '1b' should be letters, digits and underscores, not starting with a digit or two underscores` |
| a label value that is not a string | `label 'shop' should be a string, got number` |
| a name used before as another kind | `metric 'orders_total' is a counter, so it cannot be used as a gauge` |
| one of the server's own three names | `metric 'http_requests_total' is one the server records itself, so give it another name` |

## counter, add

```text
fn Metrics.counter(name: string, labels: record)
fn Metrics.add(name: string, labels: record, amount: number)
```

Add one, or an amount, to a counter, which starts at 0 and only goes up.

```js
Metrics.counter("orders_total", { shop: "north" })
Metrics.counter("orders_total", { shop: "north" })
Metrics.add("bytes_sent_total", {}, 512)
print(Metrics.render())
```

```output
# TYPE bytes_sent_total counter
bytes_sent_total 512
# TYPE orders_total counter
orders_total{shop="north"} 2
```

| Case | Error |
|---|---|
| an amount below 0 | `metric 'orders_total' is a counter, which only goes up, so it cannot add -1` |

## gauge

```text
fn Metrics.gauge(name: string, labels: record, value: number)
```

Sets a value that goes up and down, such as the length of a queue. The last value set is the one shown.

```js
Metrics.gauge("queue_length", {}, 12)
Metrics.gauge("queue_length", {}, 9)
print(Metrics.render())
```

```output
# TYPE queue_length gauge
queue_length 9
```

## observe, buckets

```text
fn Metrics.observe(name: string, labels: record, value: number)
fn Metrics.buckets(name: string, bounds: list<number>)
```

`observe` records a value in a histogram: how many values were at most each bound, how many there were, and their sum. The bounds suit seconds, from 0.005 to 10, unless `buckets` gives others before the first value.

```js
Metrics.buckets("basket_items", [1, 5, 10])
Metrics.observe("basket_items", {}, 3)
Metrics.observe("basket_items", {}, 12)
print(Metrics.render())
```

```output
# TYPE basket_items histogram
basket_items_bucket{le="1"} 0
basket_items_bucket{le="5"} 1
basket_items_bucket{le="10"} 1
basket_items_bucket{le="+Inf"} 2
basket_items_sum 15
basket_items_count 2
```

| Case | Error |
|---|---|
| bounds that are empty or do not go up | `buckets of 'basket_items' should be finite numbers in increasing order, at least one` |
| `buckets` after the first value | `histogram 'basket_items' has observations already, so its buckets are set before the first` |
| a label called `le` | `label 'le' is the bucket of histogram 'basket_items', so give it another name` |

## render

```text
fn Metrics.render() -> string
```

Everything recorded so far, by the program and by the server, in the Prometheus text format, sorted by name. It is `""` when there is nothing.

```js
print(Metrics.render() == "")
```

```output
true
```

## expose

```text
fn Metrics.expose(path: string)
```

Makes the server answer a `GET` of that path with what `render` gives, without calling the handler. Whoever can reach the server can read it.

```js
fn handle(request: Request) -> Response {
    return Response.text("hello")
}

Metrics.expose("/metrics")
Http.serve(8080, handle)
```

```js
print(Http.get("http://localhost:8080/metrics").headers["content-type"])
```

```output
text/plain; version=0.0.4; charset=utf-8
```

| Case | Error |
|---|---|
| a path without a `/` at the start, or with a query | `Metrics.expose needs a path starting with '/' and without a query, got 'metrics'` |
| a second path | `Metrics.expose was given '/metrics' already, so it cannot also answer '/stats'` |

## requests

```text
fn Metrics.requests(on: bool)
```

Turns the server's own metrics off, or on again: `http_requests_total`, `http_request_duration_seconds` and `http_requests_in_flight`. They are on until turned off.

```js
fn handle(request: Request) -> Response {
    return Response.text("hello")
}

Metrics.requests(false)
Metrics.expose("/metrics")
Http.serve(8080, handle)
```

```js
Http.get("http://localhost:8080/")
print(Http.get("http://localhost:8080/metrics").body == "")
```

```output
true
```
