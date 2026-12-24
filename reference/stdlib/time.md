# Time

`Time` is the clock and the calendar: what time it is, waiting for a while, and measuring how long something takes. Everything that reads the clock, waits or looks up a time zone is `uses Time`.

A `Time` is one moment, as the calendar and the clock of a time zone show it. It is exact to the millisecond and covers the years 1 to 9999 in the calendar used today, also for the time before that calendar was introduced.

| Field | Holds |
|---|---|
| `unix` | the seconds since the start of 1970 in UTC, with up to three decimals; the same number `Process.now` gives, and what a token's `exp` is written in |
| `year` | 1 to 9999 |
| `month`, `day` | 1 to 12, 1 to 31 |
| `hour`, `minute`, `second` | 0 to 23, 0 to 59, 0 to 59 |
| `millisecond` | 0 to 999 |
| `offset` | how many seconds the zone is ahead of UTC at that moment |
| `zone` | `"UTC"`, an offset such as `"+02:00"`, or a name such as `"Europe/Zurich"` |

The methods give a new `Time` and leave the old one as it was. `==` compares all fields, so the same moment in two zones is not equal; compare `unix` for that, or use `is_before` and `is_after`.

## now

```text
fn Time.now() -> Time uses Time
```

The moment the call is made, as the computer's clock has it, in UTC. That clock can be set, and then jumps; to measure how long something took, use `Time.clock`.

```js
let now = Time.now()
print(now.year > 2025, now.unix > 1700000000)
```

```output
true true
```

## at

```text
fn Time.at(unix: number) -> Time
```

The moment that many seconds after the start of 1970, in UTC. A negative number is before it.

```js
let t = Time.at(1798126200)
print(t.year, t.month, t.day, t.hour, t.minute)
print(Time.at(-1).year)
```

```output
2026 12 24 15 30
1969
```

| Case | Error |
|---|---|
| a moment outside the years 1 to 9999 | `a Time needs a year from 1 to 9999, and 1000000000000 seconds from 1970 are outside them` |

## date, with_time

```text
fn Time.date(year: number, month: number, day: number) -> Time
fn Time.with_time(self, hour: number, minute: number, second: number) -> Time
```

`Time.date` is the start of a day in UTC. `with_time` is another time of the same day, in the same zone.

```js
let party = Time.date(2026, 12, 24).with_time(18, 30, 0)
print(party.iso())
```

```output
2026-12-24T18:30:00Z
```

| Case | Error |
|---|---|
| a day the month does not have | `Time.date needs a day in February 2026 from 1 to 28, got 29` |
| any other part out of range | `Time.date needs a month from 1 to 12, got 13`, `with_time needs an hour from 0 to 23, got 24` |

## in_zone, local, utc, with_zone

```text
fn Time.in_zone(self, zone: string) -> Time uses Time
fn Time.local(self) -> Time uses Time
fn Time.utc(self) -> Time
fn Time.with_zone(self, zone: string) -> Time uses Time
```

The first three give the same moment as another place's clock shows it: in a named zone, in the zone the computer is set to, and in UTC. `with_zone` keeps what the clock shows and changes the zone, so it is another moment: half past six in Tokyo is not half past six in Zurich.

```js
let call = Time.date(2026, 7, 1).with_time(18, 30, 0).with_zone("Asia/Tokyo")
print(call.iso())
print(call.in_zone("Europe/Zurich").iso())
print(call.in_zone("-05:00").iso())
print(call.utc().iso())
```

```output
2026-07-01T18:30:00+09:00
2026-07-01T11:30:00+02:00
2026-07-01T04:30:00-05:00
2026-07-01T09:30:00Z
```

A zone is `UTC`, an offset, or a name of the form `Europe/Zurich`. Names are read from the files the system keeps in `/usr/share/zoneinfo`, whatever `--allow` gives, and a file is read once per run. For years after the last change in the file the rule at its end goes on, so summer time in 2100 is what today's law says. The computer's own zone is what the environment variable `TZ` names, else what `/etc/localtime` holds, else UTC.

When clocks are set forward some times do not exist, and when they are set back some come twice. A time that does not exist is moved on by the hour that was left out, and of two the earlier one is taken:

```js
let zurich = Time.date(2026, 3, 29).with_time(2, 30, 0).with_zone("Europe/Zurich")
print(zurich.iso())
print(Time.date(2026, 10, 25).with_time(2, 30, 0).with_zone("Europe/Zurich").iso())
```

```output
2026-03-29T03:30:00+02:00
2026-10-25T02:30:00+02:00
```

| Case | Error |
|---|---|
| a name the system does not know | `no time zone 'Europe/Zurch', the names are like Europe/Zurich, UTC or +02:00` |
| a system without zone files, as some containers are | `no time zone 'Europe/Zurich', this system has none of the folders with time zones: /usr/share/zoneinfo, ...; UTC and offsets such as +02:00 always work` |
| `TZ` set to something that is no zone | `the environment variable TZ names no time zone, it is 'Zurich'` |
| a name, or `local`, in the playground | `the time zone 'Europe/Zurich' is not available in the playground, which knows UTC and offsets such as +02:00` |

## add, add_days, add_months, add_years

```text
fn Time.add(self, seconds: number) -> Time
fn Time.add_days(self, days: number) -> Time
fn Time.add_months(self, months: number) -> Time
fn Time.add_years(self, years: number) -> Time
```

`add` moves by an exact length. The others move in the calendar and leave the time of day as it is, so a day is 23 or 25 hours long when the clock is changed. Negative numbers go back. When the month reached has no such day, its last day is taken: a month after the 31st of January is the 28th or 29th of February, and a year after the 29th of February is the 28th.

```js
let t = Time.date(2026, 1, 31)
print(t.add(90 * 60).iso())
print(t.add_days(1).iso(), t.add_months(1).iso(), t.add_months(2).iso())
print(Time.date(2024, 2, 29).add_years(1).iso())
```

```output
2026-01-31T01:30:00Z
2026-02-01T00:00:00Z 2026-02-28T00:00:00Z 2026-03-31T00:00:00Z
2025-02-28T00:00:00Z
```

Two steps of one month are therefore not always one step of two: count from the first date, `start.add_months(n)`, and not from the last one.

| Case | Error |
|---|---|
| days, months or years that are not whole | `add_days needs a whole number, got 0.5` |
| a result outside the years 1 to 9999 | `add_years needs a number that stays in the years 1 to 9999, got 9000` |

## start_of_day, start_of_week, start_of_month, start_of_year

```text
fn Time.start_of_day(self) -> Time
fn Time.start_of_week(self) -> Time
fn Time.start_of_month(self) -> Time
fn Time.start_of_year(self) -> Time
```

The first moment of the day, week, month or year the time is in, in its own zone. A week starts on Monday; the last moment of one is `t.start_of_week().add_days(7).add(-0.001)`.

```js
let t = Time.date(2026, 12, 24).with_time(15, 30, 0)
print(t.start_of_day().iso(), t.start_of_week().iso())
print(t.start_of_month().iso(), t.start_of_year().iso())
```

```output
2026-12-24T00:00:00Z 2026-12-21T00:00:00Z
2026-12-01T00:00:00Z 2026-01-01T00:00:00Z
```

## since, days_since, is_before, is_after

```text
fn Time.since(self, other: Time) -> number
fn Time.days_since(self, other: Time) -> number
fn Time.is_before(self, other: Time) -> bool
fn Time.is_after(self, other: Time) -> bool
```

`since` is the seconds from the other time to this one, negative when this one is earlier. `days_since` counts midnights: from one minute before to one minute after midnight is 1 day.

```js
let ordered = Time.date(2026, 12, 20).with_time(23, 59, 0)
let arrived = Time.date(2026, 12, 24).with_time(0, 1, 0)
print(arrived.since(ordered), arrived.days_since(ordered))
print(ordered.is_before(arrived), ordered.is_after(arrived))
```

```output
259320 4
true false
```

To sort times, sort by their number: `times.sort_by(fn(t: Time) -> number { return t.unix })`.

## weekday, day_of_year, week, week_year

```text
fn Time.weekday(self) -> number
fn Time.day_of_year(self) -> number
fn Time.week(self) -> number
fn Time.week_year(self) -> number
```

The weekday is 1 for Monday to 7 for Sunday. Weeks are counted as ISO 8601 does: week 1 is the one with the year's first Thursday, so the first days of January may be in the last week of the year before, and `week_year` is the year the week belongs to.

```js
let t = Time.date(2027, 1, 1)
print(t.weekday(), t.day_of_year())
print("week ${t.week()} of ${t.week_year()}")
```

```output
5 1
week 53 of 2026
```

## is_leap_year, days_in_month

```text
fn Time.is_leap_year(year: number) -> bool
fn Time.days_in_month(year: number, month: number) -> number
```

```js
print(Time.is_leap_year(2024), Time.is_leap_year(1900))
print(Time.days_in_month(2024, 2), Time.days_in_month(2026, 2))
```

```output
true false
29 28
```

A year outside 1 to 9999 or a month outside 1 to 12 breaks a `requires` of the function.

## iso, http

```text
fn Time.iso(self) -> string
fn Time.http(self) -> string
```

`iso` is the form of ISO 8601 and RFC 3339, for files, databases and JSON, with milliseconds only when there are some. `http` is the form of HTTP headers and e-mail (RFC 1123), always in UTC.

```js
let t = Time.at(1798126200.25)
print(t.iso(), t.in_zone("+01:00").iso())
print(t.http())
```

```output
2026-12-24T15:30:00.250Z 2026-12-24T16:30:00.250+01:00
Thu, 24 Dec 2026 15:30:00 GMT
```

## format

```text
fn Time.format(self, pattern: string) -> string
```

Writes the time by a pattern, in which these letters stand for its parts:

| Letters | Stand for | Example |
|---|---|---|
| `yyyy`, `yy` | the year, with four digits or its last two | `2026`, `26` |
| `MMMM`, `MMM` | the month's English name, whole or its first three letters | `December`, `Dec` |
| `MM`, `M` | the month's number, with two digits or as few as it needs | `03`, `3` |
| `dd`, `d` | the day of the month | `05`, `5` |
| `EEEE`, `EEE` | the English weekday, whole or its first three letters | `Thursday`, `Thu` |
| `HH`, `H` | the hour, 0 to 23 | `09`, `9` |
| `hh`, `h` | the hour, 1 to 12, for use with `a` | `09`, `9` |
| `a` | `AM` or `PM` | `PM` |
| `mm`, `m` | the minute | `07`, `7` |
| `ss`, `s` | the second | `08`, `8` |
| `SSS` | the millisecond, with three digits | `250` |
| `XXX` | the offset from UTC, `Z` for none | `+01:00` |
| `z` | the zone's short name | `CET` |

Everything that is not a letter stands for itself. Letters that are only text go between single quotes, and two single quotes are one.

```js
let t = Time.date(2026, 12, 24).with_time(15, 5, 0)
print(t.format("yyyy-MM-dd HH:mm"))
print(t.format("EEEE, d MMMM 'at' h:mm a"))
print(t.format("h 'o''clock'"))
```

```output
2026-12-24 15:05
Thursday, 24 December at 3:05 PM
3 o'clock
```

A letter that means nothing is an error, so `YYYY` or `DD` cannot go wrong quietly:

```js
print(Time.at(0).format("DD.MM.yyyy"))
```

```error
error[K402]: 'DD' has no meaning in a time pattern, which is made of yyyy yy MMMM MMM MM M dd d EEEE EEE HH H hh h mm m ss s SSS a XXX z, and text between single quotes
 --> main.kp:1
  |
1 | print(Time.at(0).format("DD.MM.yyyy"))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

## parse, parse_as

```text
fn Time.parse(text: string) -> Time?
fn Time.parse_as(text: string, pattern: string) -> Time?
```

`Time.parse` reads what `iso` and `http` write: `2026-12-24T15:30:00Z`, with a space instead of the `T`, without seconds, or a date alone, and `Thu, 24 Dec 2026 15:30:00 GMT`. Digits after the milliseconds are dropped. `Time.parse_as` reads by a pattern with the letters of `format`. Both give `none` when the text is something else or names a day that does not exist, and both take text without an offset as UTC; `with_zone` puts it into another zone.

```js
let sent = Time.parse("2026-12-24 16:30:00+01:00")
if sent != none {
    print(sent.utc().iso())
}
print(Time.parse("2026-02-30"))
let due = Time.parse_as("24.12.2026 18:30", "dd.MM.yyyy HH:mm")
if due != none {
    print(due.with_zone("Europe/Zurich").iso())
}
```

```output
2026-12-24T15:30:00Z
none
2026-12-24T18:30:00+01:00
```

In `parse_as` a part of one letter (`d`, `H`) reads one or two digits and the others exactly as many as they have letters. `yy` is a year from 2000 to 2099, names are read in any case, and a weekday has to be the right one. A part the pattern leaves out is that of the start of 1970.

| Case | Error |
|---|---|
| `z` in the pattern | `a time cannot be read by 'z', a zone's short name stands for several zones; read an offset with XXX` |
| `h` without `a`, or `a` without `h` | `reading a time by "h:mm" needs both h and a, or H for hours from 0 to 23` |

## duration, parse_duration

```text
fn Time.duration(seconds: number) -> string
fn Time.parse_duration(text: string) -> number?
```

A length of time as people write it, and back to seconds. The units are `d`, `h`, `m`, `s` and `ms`. Lengths below a second are written in milliseconds, longer ones to the millisecond.

```js
print(Time.duration(7500), Time.duration(90061.5), Time.duration(0.0125))
print(Time.parse_duration("2h 5m"), Time.parse_duration("1.5h"), Time.parse_duration("soon"))
```

```output
2h 5m 1d 1h 1m 1.5s 12.5ms
7500 5400 none
```

`parse_duration` wants a unit after every number and the units in the order above, each at most once; the space between them may be left out, and a `-` in front makes the whole negative. Anything else gives `none`.

| Case | Error |
|---|---|
| more than 1000000000000 seconds | `Time.duration needs at most 1000000000000 seconds, got inf` |

## sleep

```text
fn Time.sleep(seconds: number) uses Time
```

Waits that many seconds, which may be a fraction, and goes on. A task that sleeps gives its worker to the other tasks, so ten thousand of them can sleep at once. The top level and a request handler just wait.

```js
let done = channel()
for n in [3, 1, 2] {
    spawn(fn() {
        Time.sleep(n / 10)
        send(done, n)
    })
}
print(receive(done), receive(done), receive(done))
```

```output
1 2 3
```

| Case | Error |
|---|---|
| less than 0 or more than 10000000000 seconds | `Time.sleep needs 0 to 10000000000 seconds, got -1` |

The same table holds for `Time.after`. A task still asleep when the program ends is stopped, with a [warning](../08-tasks-and-channels.md#when-the-program-ends) that it was still running.

## after

```text
fn Time.after(seconds: number) -> channel uses Time
```

A channel that gets one value, the number 1, after that many seconds, and is then closed. In a `select` it is the arm that gives up:

```js
let answers = channel()
select {
    answer = receive(answers) => print("got", answer)
    receive(Time.after(0.1)) => print("no answer in time")
}
```

```output
no answer in time
```

Written inside the `select`, the time starts anew each time the `select` runs. To give a whole loop one limit, make the channel before the loop: once the time is over the closed channel is always ready, so its arm runs whenever no earlier arm can.

## every

```text
fn Time.every(seconds: number) -> channel uses Time
```

A channel that gets a value every so many seconds, the number of the beat, counted from 1. `close` stops it, and so does nobody holding the channel any more.

```js
let beat = Time.every(0.05)
for _ in range(3) {
    print("beat", receive(beat))
}
close(beat)
```

```output
beat 1
beat 2
beat 3
```

The beats keep to the time of the call and do not drift. When the program is slower than they are, one beat waits in the channel and those after it are left out, so the numbers have a gap.

| Case | Error |
|---|---|
| less than 0.001 or more than 10000000000 seconds | `Time.every needs 0.001 to 10000000000 seconds, got 0` |
| `send` on it, or on `Time.after` | `a timer cannot be sent values` |

## clock

```text
fn Time.clock() -> number uses Time
```

The seconds since some moment early in the program, as a fraction. It only ever goes forward, whatever happens to the computer's clock, so the difference of two calls is how long the time between them was.

```js
let started = Time.clock()
Time.sleep(0.05)
let took = Time.clock() - started
print(took >= 0.05)
```

```output
true
```

## measure

```text
fn Time.measure(work: fn() -> any) -> number uses Time
```

Calls the function and gives the seconds it took. What the function returns is dropped.

```js
let took = Time.measure(fn() -> number {
    return range(100000).sum()
})
print(took > 0, took < 5)
```

```output
true true
```
