# 1. The scheduler, tasks and channels

This chapter describes how Khipu runs tasks: what `spawn` copies, where a task runs, how it waits on a channel and is woken, how a deadlock is found, and what happens to tasks when the program ends. It rests on `src/task.rs`, with the time slices and the loop gate in `src/vm.rs` and the end of the program in `src/main.rs`. The rules a program sees are stated in [the reference's chapter on tasks and channels](../reference/08-tasks-and-channels.md); this chapter is about the machinery behind them, and ends with what to check when that machinery changes.

Every `excerpt` block below is copied from the file it names, and `python3 scripts/check-docs.py` fails if the file no longer contains it as written, so the code shown here is the code that runs.

## The pieces

A running program has three kinds of thread. The thread that runs the top level is started by `main` in `src/main.rs`. The workers are started at the first `spawn`. Other threads, such as the HTTP server's, can deliver values into channels from outside.

```text
 top-level thread                worker 0          worker 1   ...   worker N-1
 ----------------                --------          --------         ----------
 runs the program                tasks: {3, 7}     tasks: {4}
 waits on wake  <-- Program -->  ready: [7]        ready: []
                     World       parked: {3}       parked: {4}
                     live,       inbox  <--- wake(worker, task) from a sender
                     blocked,
                     names,          ^
                     waiting         |  jobs not yet started
                                 POOL: jobs [5, 6], idle [1]
```

Four structures hold the state.

- A `Channel` is a mutex over a `ChannelState`: a queue of packed values, a queue of `Waiter`s, a `closed` flag and an optional `failure`. A channel made by `channel()` has no `port`; one made by `endpoint`, such as a websocket or a Redis subscription, carries one.
- `POOL` is one static queue of `Job`s, tasks spawned and not yet started, with the list of workers that are idle.
- Each `Worker` has an `inbox` (the tasks to wake, and a `poked` flag for new jobs) and a `signal` condvar. Beside them are the flags of [a calculation that must give way](#loops-inside-tasks). Everything else a worker owns, its tasks with their VMs, in `ready` or in `parked`, is in the thread-local `DESK` and is touched by no other thread.
- A `Program` is an `Arc<Bookkeeping>`: the `World` behind a mutex, and the `wake` condvar the top level sleeps on.

```excerpt src/task.rs
struct World {
    live: usize,
    blocked: usize,
    names: HashMap<u64, Arc<str>>,
    waiting: HashMap<u64, bool>,
    serving: HashSet<u64>,
    failures: Option<(u64, Vec<Error>)>,
}
```

`live` counts the top level and every task spawned and not finished, started or not. `blocked` counts those of them waiting on channels that only the program can send to. `names` maps each task started by `spawn` to the name of its function, and `waiting` holds the tasks that are blocked right now, each with whether its wait is counted; both serve the warning at the end of the program. `serving` holds the tasks inside `Http.serve`, and `failures` is used by [`khipu test`](#tasks-of-a-test) alone.

## Spawning a task

`spawn(f, args...)` in `src/task.rs` takes a function written in Khipu. It refuses a built-in such as `print` with `spawn needs a function written in Khipu, got the built-in 'print'`, since a task's VM can only start a closure, and anything else with `spawn needs a function, got number`. It takes the function's name from `Proto::label` and passes the whole argument list to `pack`. `enqueue` then does four things in this order:

1. takes the spawning thread's `Program` and a fresh task number from `NEXT`, one atomic counter for the process, so task numbers grow in the order tasks are spawned. They are not dense: the top level draws a fresh number from the same counter for every wait it begins;
2. under the `World` lock, adds 1 to `live` and records the name;
3. pushes a `Job` onto `POOL` carrying the packed values, the program's folder, the `Program`, the id of the HTTP request in force on the spawning thread, which `crate::log::current` returns, and the optional callback `done`;
4. pops one idle worker, if there is one, sets its `poked` flag and signals it.

`live` goes up before the job can be seen by any worker, so no worker can finish a task whose start was never counted, and the top level cannot see `blocked >= live` while a job sits in the queue.

The workers are started by `workers()` the first time `enqueue` runs: one per core that `std::thread::available_parallelism` reports, or 4 when it reports none, each named `khipu-worker-N` with a 256 MiB stack. With them starts one thread named `khipu-clock`, described under [Loops inside tasks](#loops-inside-tasks). They live as long as the process.

### What is copied

`pack` turns values into a `Graph`, a list of `Node`s and the `Slot`s of the roots, which owns no `Rc` and so may cross to another thread. A number, bool, `none`, string or bytes value becomes a `Slot` holding its own copy, but for text and bytes that many places share (below). A built-in becomes a `&'static Native` and a channel an `Arc<Channel>`, so both stay the same object on the other side. Everything else, a list, map, set, record, cell, function, struct type, instance, enum type or enum value, becomes a node, and `Packer::node` remembers each one by its address: a value reached twice is packed once, and a value that reaches itself is found in `Packer::seen` while it is still being built, its node holding the placeholder `Node::Pending` until then, so cycles pack without recursing forever.

A string or bytes value that one place holds is copied into its slot. One that several places hold is copied into the slot too, until such copies come to 1,024 bytes, each counted as its length and 48 more; after that, and at once when it is long, it becomes a node of its own, so the copy has it once as well. A list of 10,000 products that name five metals gets a few dozen strings for them and not 10,000, and a list that holds one long text many times gets one. The first kilobyte is let through because remembering a string costs more than copying a short one, and most messages are small. The field names of a record are a node too, and a record with the names of one of the last eight such nodes uses that one, so the records of a table share one `Shape` in the copy, whether or not they did before. A field cache then finds the shape it knows instead of comparing names. Experiment 40 ([experiments/40-workers-share-what-never-changes.md](../experiments/40-workers-share-what-never-changes.md)) has the sizes.

A function packs as its `PortableProto`, the cells it captured and a node for its module's globals. That node holds only the globals the graph can reach, which is why a task sees each global it uses as it was at the `spawn` and does not pay for the others.

What can be reached is found from the values and not by reading the program. The compiler asks for every global slot through `Compiler::global`, which also adds the slot to `Proto::globals` of the function being compiled, and `pack_proto` joins to a function's list those of the functions written inside it. When `Packer` meets a function, wherever it is, in an argument, a captured variable, a list, a method or another global, it queues it. `pack` then empties the queue: for each function it packs the values its list names, which can put more functions in the queue.

```excerpt src/task.rs
    while let Some((store, node, proto)) = packer.functions.pop() {
        packer.globals(&store.borrow(), node, &proto);
    }
```

All functions of one module in the graph share one node, so the node ends up with the globals any of them uses. A global left out is empty in the copy. The names are all there, behind an `Arc` that every copy shares, so a slot that was already empty at the `spawn` is still reported by its name.

The compiler adds three globals that the bytecode of a function with a loop may not name. The loop's kernel is bound to `range`, `len` and `push`, whether the loop calls them or not, and if some of its tasks held one of them and others did not, a worker would compile the loop again and again.

`pack_proto` copies the bytecode, constants, inner functions, struct and enum tables and patterns, and, since Experiment 4, the loop sources, the function's source, the struct layouts and the top-level flag, which a native kernel needs (see [Loops inside tasks](#loops-inside-tasks)). Protos are cached per thread in `PACKED` and `UNPACKED`, keyed by address, so a function spawned a thousand times is packed once on the spawning thread and unpacked once on each worker, and every task of that function on a worker shares one `Proto`. `unpack_proto` fills both, so a task that hands its function on, to `spawn` or `send`, sends the `PortableProto` it came as and not a new copy of it.

`unpack` works in passes so that shared and cyclic values come back shared and cyclic: it first makes every shared string and an empty list, record or cell for each such node, `build` then makes every function, type, instance and enum value, and `fill` puts the contents into the lists, records, cells, globals and instances. A list that is still the two ends `range` gave it crosses as those two numbers, and `unpack` makes the list of numbers, since a loop's kernel takes a list and not a range. `send` uses the same `pack`, and `receive` the same `unpack`, so a value sent on a channel is copied exactly as an argument to `spawn` is.

`unpack` only reads the graph, and a graph holds nothing that belongs to one thread, so several threads may unpack one at the same time. `Http.serve` packs its handler once, gives each of its threads an `Arc` of the graph, and the last to make its copy frees it.

### Where a task runs

A worker loops in `run_worker`, and one step of the loop is `turn`. It drains the inbox, moving every woken task that is parked into `ready`. If `ready` is empty and no task waits at a loop to be woven (see [Loops woven together](#loops-woven-together)), it takes the next job from `POOL` and starts it. Then it resumes the first ready task. When there was nothing to do, the worker puts itself on the idle list and sleeps on its `signal` until a task is woken or it is poked.

A task that has just given way can run again at once, so with this alone a new task would wait until every long one had ended. After a task gives way, `turn` therefore also asks `Pool::other` for a job, with three limits, since a task never leaves the worker that started it and one that is taken too early waits there while other workers are done:

- The job must run another function than the tasks the worker has. The tasks of a batch run one function and are all long or all short, so a batch is shared out as if this rule did not exist: a worker takes the next one when it has finished one. `other` looks at the first 64 jobs (`LOOKS_AT`).
- The worker must have fewer than `MOST_AT_ONCE`, 4, tasks that can run.
- There must be more jobs than workers on their way to fetch one (`coming`), which counts the threads that are still starting.

A job that was just taken runs at once, before the other tasks in `ready`. At the back of `ready` it could end up behind a task that blocks the thread in a built-in, such as `File.read` on a pipe. It would then wait for as long as that lasts, on a worker it can no longer leave, while others sleep.

`start` unpacks the job, makes a fresh `Vm::task` for it, and calls `Vm::prepare`, which checks that it was given a closure and the number of arguments; a wrong count ends the task at once through `finish`. A started task belongs to its worker for its whole life. There is no stealing between workers: a task woken later is resumed by the worker that parked it, and a worker that is busy takes no new one but in the cases just named, or as a partner for a task at a loop.

Before resuming a task the worker sets two thread-locals, `CURRENT` to the worker and task numbers and `RUNNING` to the task's `Program`, and clears both afterwards. Everything a task does that touches the scheduler, `spawn`, `receive`, `select`, reads them, so a task spawned from a task belongs to the same program as its spawner.

`Vm::resume` returns in one of four ways. The error `BLOCKED` means the task is waiting on a channel, and the worker puts it in `parked`. The error `YIELDED` means its time slice is over, and it goes to the back of `ready`. The error `MEETS` means it has come to a loop that can be woven, and it goes to `waiting`. Anything else means the task finished, by returning or by failing, and goes to `finish`.

### Taking turns

A task's VM is made with `preemptive` set. `budget` starts at `SLICE` in `src/vm.rs`, 10,000, and goes down by one on every call of a Khipu function and every backward jump, which is every turn of a loop running on the bytecode. When it reaches zero it is set back to `SLICE` and a preemptive VM saves its current frame and returns `YIELDED`. At a call the frame is saved with the instruction pointer one back, so the call runs again when the task resumes. At a backward jump, in `Code::Jump` and `Code::PopJump`, the frame is saved with the instruction pointer already at the jump's target, after `PopJump` has popped what it pops, so the task resumes at the head of the loop and the jump is not run twice. A blocking built-in uses the same trick: when `receive` or `select` returns `BLOCKED`, the VM saves the frame one instruction back, so on resume the whole call runs again from the start. A built-in that blocks must therefore be safe to call twice.

## Waiting on a channel

`send` on a channel made by `channel()` packs its value and calls `push`. `push` takes the channel's lock, refuses a closed channel, appends the value, and pops waiters until it finds one still armed. Once it has let go of the channel's lock it wakes that one. `send` never waits, and the queue has no limit.

`receive(ch)` is `wait_for(&[ch])`, and the statement `select { ... }` becomes a call to the built-in `select#` with the list of the arms' channels, which is `wait_for` over all of them, returning the index of the arm chosen and its value. There is one waiting path for both.

### The armed flag

A wait is one `Arc<Wait>`, made by `World::begin`, whose flag `armed` is true when the wait begins. `take_or_wait` walks the channels in order. On each it takes the oldest queued value if there is one, returns the channel's failure if it has one, or returns `none` if it is closed; otherwise it drops the disarmed waiters from that channel and appends a new `Waiter` sharing the same `Wait`. Whoever swaps `armed` from true to false first owns the wait:

```excerpt src/task.rs
        if waiter.wait.armed.swap(false, Ordering::AcqRel) {
            return Some(waiter);
        }
```

So one value wakes one wait, however many channels the wait is registered on, and a `select` that registered on three channels is woken by whichever is sent to first. The waiters it left on the other two stay in their queues disarmed. `push` skips them, and the next `take_or_wait` on that channel drops them.

```text
 select over a, b, c, none ready:

 a.waiters: [.. W]   b.waiters: [.. W]   c.waiters: [.. W]      W.armed = true
                          |
           send(b, v):  push finds W, swaps armed to false, wakes it
                          |
 a.waiters: [.. w]   b.queue: [v]        c.waiters: [.. w]      w = disarmed, skipped later
                          |
           the task resumes, select# runs again, takes v from b, returns [1, v]
```

The woken task does not receive the value it was woken by. It runs `wait_for` again from the start, as described in [Taking turns](#taking-turns), and walks the channels in arm order. That is why the earliest ready arm always wins, and why a task whose value was taken by another receiver in the meantime simply registers and waits again.

### Counting the wait

`wait_for` decides first whether this wait counts as blocked:

```excerpt src/task.rs
    let counted = channels.iter().all(|channel| !channel.outside());
```

Under the `World` lock, `World::begin` adds the wait to `blocked` before it looks at any channel, and then `take_or_wait` walks them. The count is taken back off by `World::end`, under the same lock, and `over` makes sure that happens once, whoever comes first:

```excerpt src/task.rs
    fn end(&mut self, wait: &Wait) -> bool {
        let first = !wait.over.swap(true, Ordering::AcqRel);
        self.blocked -= usize::from(first && wait.counted);
        first
    }
```

The side that waited calls it as soon as it stops waiting: when a channel was ready, and on the top level also when the sleep ends. The sender's side calls it in `Waiter::woken`:

```excerpt src/task.rs
    fn woken(&self) -> bool {
        {
            let mut world = lock(&self.program.world);
            if !world.end(&self.wait) {
                return false;
            }
            world.waiting.remove(&self.task);
        }
        match self.worker {
            Some(worker) => wake(worker, self.task),
            None => {
                drop(lock(&self.program.world));
                self.program.wake.notify_all();
            }
        }
        true
    }
```

A sender swaps `armed` under the channel's lock and only then takes the `World` lock, and in between the waiter may already have seen the flag, taken the value and gone on to wait for something else. If only the sender took the count off, that waiter would be in `blocked` twice for a moment, and a program with one busy task could be told of a deadlock while the answer was on its way. So a waiter that goes on ends its own wait, and `woken` returns `false` to the sender that comes late. That sender's value may still lie in the queue, since a `select` can have gone on with a value from another channel, so `push` then wakes the next armed waiter, which finds the value or waits again.

When nothing was ready, the task inserts its number into `waiting`, notifies `wake` so the top level can look at the counts again, and returns `BLOCKED`. When a sender later wins the swap, `Waiter::woken` ends the wait, removes the task from `waiting`, and calls `wake(worker, task)`, which pushes the task number onto that worker's inbox and signals it. The worker moves the task from `parked` to `ready` the next time round its loop.

The worker cannot miss this wake-up. The task is put in `parked` by the same thread that ran it, right after `resume` returns, and that thread only reads its inbox at the top of its loop, after that. A wake-up for a task the worker has not parked is dropped, which happens only when the task had already found a value on a later channel of its own walk and carried on.

### Why socket waits are not counted

A channel with a `port` is fed from outside the program: a websocket by the server's event loop, the events of another server and a Redis subscription by a reader thread, each through `deliver` or `deliver_record`, which call `push`. A `send` on such a channel never touches its queue or its waiters; it goes straight to `Endpoint::send`, which writes to the socket and says whether the other side is still there. Nothing the program does decides whether a value will come, so a task waiting on one is not stuck even if every other task is. `counted` is false when any channel in the wait has a port, so a `select` over a plain channel and a socket is not counted either. An uncounted wait still registers its `Waiter` and is woken the same way; it only leaves `blocked` alone and is marked as not counted in `waiting`, which keeps it out of the deadlock check and out of the warning at the end.

### Waiting for time to pass

`Time.sleep(n)` is written in `src/prelude.kp` as a `receive` on a timer's channel, so a sleeping task is parked like any other and there is no second way to wait. The channel has a `port` too, one whose `timed` is true. `src/timer.rs` keeps the timers in a heap, the next one due on top, and one thread, `khipu-timer`, which sleeps until then, delivers a number to the channel and closes it, or puts the timer of `Time.every` back with its next beat. The heap holds only a weak reference to the channel: when nobody has the channel any more, or it was closed, its timer is dropped, at the latest when the heap has doubled. A task in such a wait goes on by itself, so it is not put in `waiting` and `unfinished` counts it as running.

## The top level waits differently

The top level is not a task: `CURRENT` is empty on its thread, and it has no worker to park on. `wait_for` sends it down a second path, which registers a `Waiter` with no worker and then sleeps on the program's `wake` condvar under the `World` lock:

```excerpt src/task.rs
        while wait.armed.load(Ordering::Acquire)
            && (!counted || world.blocked < world.live)
            && !world.failed()
            && !crate::interrupt::asked()
        {
```

It wakes when its own wait is disarmed, and then loops to walk the channels again, or when the counts change, or when Ctrl-C at the prompt asks the program to stop. `wake` is notified when a task blocks on a counted wait, when a task finishes, and when a waiter with no worker is woken. In that last case `Waiter::woken` takes the `World` lock and drops it before notifying. The top level checks `armed` and goes to sleep under that lock in one step, so a waker that has taken it either ran before the check, and the check sees `armed` false, or runs after the top level is asleep, and the notification reaches it. Without the lock, a value from a socket could arrive between the check and the sleep and be lost.

### Detecting a deadlock

`live` starts at 1, for the top level, when `program()` makes the `World`, and a server adds 1 for each of its threads. When the top level is in a counted wait, it is counted in `blocked` too, so `blocked >= live` means the top level and every task spawned and not finished are all waiting on channels only the program could send to. No send can ever happen. The loop above then ends with `armed` still true, and `wait_for` disarms the wait, takes the top level back off `blocked`, and returns

```text
deadlock: every task is waiting on a channel that will never get a value
```

which the VM raises as an error on the line of the `receive` or `select`. A task still in `POOL` counts in `live` and not in `blocked`, a running task likewise, and a task in an uncounted wait likewise, so any of them keeps the check from firing.

```js
let a = channel()
let b = channel()
spawn(fn() {
    receive(b)
    send(a, 1)
})
receive(a)
```

```error
error[K601]: deadlock: every task is waiting on a channel that will never get a value
 --> main.kp:7
  |
7 | receive(a)
  | ^^^^^^^^^^
```

Here `live` is 2 and both the top level and the task are counted in `blocked`. If the task blocks first, the top level finds `blocked` at 2 as soon as it counts itself. If the top level blocks first, it sleeps with `blocked` at 1 and is notified when the task blocks.

Only the top level detects a deadlock. A task in a counted wait returns `BLOCKED` and is parked whatever the counts say, so tasks that wait on each other while the top level is busy elsewhere are not reported until the top level waits too, and not at all if it never does; they are named by the warning at the end.

### Why the counts are per program

The counts belong to a `Program`, not to the process. `RUNNING` is a thread-local, and `program()` makes a fresh `World` the first time a thread that is not running a task asks for one. A task gets its `Program` from the thread that spawned it, and a waiter records its `Program` so a send from any thread credits the right one.

They were once one `World` for the process, and that was issue #31. The test binary runs many programs at once on many threads, each with its own top level. Each of them added itself to `blocked` when it waited, while `live` counted only one top level. Two tests waiting at the same moment pushed `blocked` past what any one program had, and a program whose answer was a microsecond away was told it had deadlocked. The fix in 7bbe861 gave each program its own counts, so two programs in one process cannot see each other; the account of the measurements is under "The false deadlock" in [the audit](../docs/audit.md). For `khipu` running one file, there is one program and nothing changed.

### A server's workers

`Http.serve` starts threads of its own for its handlers, `khipu-http`, and they are not workers of the pool: a handler that waits on a channel holds its thread, down the same path as the top level. Each one has a `Seat`, reserved on the thread that called `Http.serve` before the new thread starts. It adds 1 to that program's `live`, `take` puts the program into the new thread's `RUNNING`, and dropping it takes the 1 off again. The thread that called `Http.serve` can send nothing itself, but as long as it may start another handler that could, it is not blocked either. Once there are `max_handlers`, it holds an `Idle`, which counts it in `blocked` until some of them end.

A handler's thread that is idle or busy with a request is therefore live and not blocked, and `blocked >= live` needs the most handlers there may be, all of them waiting, and every task too. Before this, each of these threads had made a `World` of its own with `live` at 1, and a handler that waited at all, for a value another handler was about to send back, was told it had deadlocked.

### More threads for the handlers

A handler keeps its thread until it has answered, whether it calculates or waits in a system call, so a server that has only its first threads, two for each core, stops answering when that many requests are slow. `Crew` in `src/http/server.rs` starts more. It belongs to the event loop, which runs on the thread that called `Http.serve` and has two reasons to be the one: it puts the requests into the queue, and it holds the values that a new thread needs a copy of.

While requests wait in the queue, the loop wakes at least every 5 milliseconds (`PATIENCE`) and asks `missing` how many threads are lacking. That is how many requests wait beyond the threads that are idle or still starting, but only if the oldest has waited for 5 milliseconds, and one of these holds:

- Nobody took a request from the queue in the last 5 milliseconds. Every handler is in the middle of something long.
- The queue moves, but over the last 50 milliseconds the process used less than 80% of the cores. The handlers wait more than they calculate, and more of them get more done.

A queue that moves while the cores are full is ordinary load. More threads would answer nothing sooner there and would each cost a copy of the program's values. There the number at most doubles each time. A stuck queue gets a thread for every request that waits, all at once: doubling took four turns from 20 threads to 220, and the small requests that came in the meantime waited up to 50 ms.

A thread costs little by itself, about 0.16 MB in a small server, but it holds a copy of the program's values. `settle` asks the packed graph for its `size`, an estimate, and lets the later threads have 256 MB of copies together (`MAX_COPIES`), the packed graph itself being one of them, unless the program says how many handlers it wants. This is settled before the first later thread starts, so a program whose one copy is over the limit is never packed a second time. The first threads have their copies whatever the size. `size` counts what every kind of node holds, with one exception: the code of a function counts as nothing, so a text written out in the source is not seen by it.

The packed graph is kept as long as threads are being started and is dropped after a quiet time, so an idle server does not hold a copy more than it needs.

Threads leave by the least number that was idle at once. `Queue::least` is that number since the last look, and every 10 seconds (`QUIET`) `shrink` lets as many go, down to the first ones. Letting a thread go when it was itself idle for a while would not work: the queue wakes its threads in turn, so with a few requests a second none of them is ever idle for long.

A thread that leaves frees its copy of the program's values. Functions and globals point at each other, so dropping them is not enough and it runs the collector (`Ready::end`). Then it ends, and its stack and functions go with it. A thread that has compiled something does not end but parks (`Queue::parked`), and `start` hands its next `Turn` to a parked thread before it makes a new one: compiled code is never freed, so it has to be bounded by the most threads there ever were, not by how often they came and went. The counters for the metrics that a thread leaves behind are taken over by the next new one. A parked thread has given back its seat, so it counts for no deadlock, and it gets a new task number with each turn, so a recording starts a new thread there with a new copy, as it was.

When twice as many requests wait as there are threads, the loop waits for a thread to take one before it reads more, but for 5 milliseconds at most, so websockets and new connections are looked after even when every handler is stuck. Without this wait a busy server with 256 connections read them in smaller pieces and used 11% more processor time for each request.

A request that waited for `wait_timeout` is taken out of the queue by `turn_away` and answered 503 from the loop.

## When a task fails

`finish` is the one way a task ends, whether it returned, raised an error, or failed in `prepare`. It takes 1 off `live`, removes the task's name and its place in `waiting`, and notifies `wake`, since a smaller `live` can complete a deadlock the top level is waiting for.

What happens to the error depends on how the task was started. A task from `spawn` has no `done` callback, and `report` prefixes the message with `in a spawned task: `, prints it against the program's source on standard error, and calls `std::process::exit(1)` from the worker. The whole program stops at once, whatever the top level is doing:

```js
let done = channel()

fn work(item: any) {
    print(1 + item)
}

spawn(work, "x")
receive(done)
```

```error
error[K305]: in a spawned task: cannot use '+' on number and string, use "${...}" to put values inside a string
 --> main.kp:4
  |
4 |     print(1 + item)
  |             ^
  = in work(item = "x")
```

A task from `spawn_with` carries a `done` callback. The websocket server starts each connection's handler this way. Its error is printed without the prefix, `done(false)` is called, which closes that socket with code 1011, and the program goes on. A handler that returns calls `done(true)`, which closes the socket with 1000.

### Tasks of a test

`khipu test` runs every test of a file in one program, so an error in a task must not end the process there. Each file has a process of its own, and there `Trial::run` in `src/suite.rs` calls `keep_failures` with the next task number. From then on `report` puts the error of a task into `failures` and notifies `wake`, and a top level that waits on a channel stops waiting, since the value may never come. An error of a task with a smaller number, one that an earlier file left running, is dropped.

After a test's body, `unfinished_since` waits for the tasks numbered from the start of that test, as `unfinished` does below, and leaves out those in `serving`, which never end. It waits for up to a second, which starts again whenever fewer of them run than before, so many tasks on a slow machine are not cut off while they end one by one. When all that are left wait on a channel and a task from before the test still runs, it goes on for up to 50 milliseconds, `FOR_AN_ANSWER`, since that task may be about to answer. `Trial::test` keeps the names of the functions still running after such a second, and calls it with 50 milliseconds first and with the rest of the second only for a name it does not know. Then `failures` hands over what was kept. A deadlock reported by the body is dropped when a task failed, because it is what the failure caused.

## When the program ends

When the top level of a file run by `khipu` finishes without an error, `run_file` in `src/main.rs` calls `unfinished` with 50 milliseconds:

```excerpt src/main.rs
    let left = khipu::task::unfinished(std::time::Duration::from_millis(50));
```

`unfinished` sleeps on `wake` for up to that long, for as long as some task in `names` is not in `waiting`, that is, until every task started by `spawn` has either finished or blocked on a channel. It then returns the names of the tasks blocked on a counted wait and of those not blocked at all, each in the order of their task numbers, which is the order they were spawned; a task in an uncounted wait is in neither list. If there are any, `run_file` prints the warning on standard error and the program still exits with status 0:

```js
fn waiter() {
    receive(channel())
}

spawn(waiter)
print("done")
```

```output
done
```

```text
warning: the program ended while 1 task was still waiting on a channel: waiter
```

The 50 milliseconds are a grace for tasks that have not reached their `receive` yet, often because a worker has not even started them, and they make the warning the same on every run when the remaining tasks all end up waiting. A task still computing when the time is up is stopped too, and named in a warning of its own, `the program ended while 1 task was still running: work`. A task in an uncounted wait is stopped without one. Tasks from `spawn_with` have no name, so they neither hold up the grace nor appear in it. When the top level stops with an error, `run_file` exits before this check. In every case the worker threads are not joined: the process exits and takes them with it.

## Recording and replaying

Tasks share nothing and meet only at channels, so what a program does follows from two things: what each call to the outside returned, and the order in which tasks spawned, sent and received. `khipu --record` writes both to one file, a line of JSON for each, in `src/record.rs`. Every built-in is called through `Native::call`, which looks at one flag and, when it is set, sorts the built-in by name: one that reaches outside has its result written, one that only shows something has its place in the order written, and one that computes is left alone. `every_native_function_is_recorded_or_known_to_need_no_recording` fails when a new built-in is in none of these groups.

`khipu replay` reads the file into a list and goes through it with one cursor. A task that comes to a recorded call waits until the line under the cursor is its own, then takes the result from the line, or does what it was going to do if it is a `send`, a `receive` or a `print`, and moves the cursor on. A task on a worker waits by parking, as for a channel, and the one that moves the cursor wakes it; the top level and the server's workers sleep on a condvar. A server writes the numbers of its handler threads when it starts them, the first ones in the line `serve` and later ones in lines called `handlers`, and the replay starts the same threads at the same places. The channels are real, and their queues fill in the recorded order. One that ends outside, a websocket or a subscription, has no other side in a replay, so what was received from it is in the line.

Task numbers are recorded at `spawn` and used again, since they are what the lines are known by. The deadlock check does not run in a replay: whether the top level found one is in the file.

## Loops inside tasks

A loop in a task's function compiles to a native kernel like a loop in the top level, which is what Experiment 4 ([experiments/4-kernels-inside-tasks.md](../experiments/4-kernels-inside-tasks.md)) changed. The `Loop` instruction in `src/vm.rs` asks two things before it gathers the loop's variables:

```excerpt src/vm.rs
                            let asks = self.meets || self.left.is_some();
                            !self.budgeted && (asks || !crate::native::refused(source))
```

`refused` is true for a loop native code has turned down, which it does for good, so such a loop costs nothing more each time it starts. A VM whose loops may be woven asks all the same, since a loop that is turned down alone can still be woven. So does a task that left the loop in the middle, since its position has to be taken up again.

`budgeted` is set only by `run_with_budget`, the caller that must be able to stop a program that never ends. A task's VM is preemptive but not budgeted, so its loops compile, each worker compiling its own copy, since the unpacked `Proto` and its tiers belong to the worker's thread. Function kernels are still gated on `!self.preemptive`, so a task's functions run on the bytecode and a task recursing deep still yields in the middle, as `tasks_take_turns_inside_deep_recursion` in `src/interpreter/tests.rs` requires.

A loop that receives, sends or sleeps never becomes a kernel, since no kernel lowers those calls, so a task waiting inside a loop still parks and frees its worker.

A kernel does not count down `budget`. It gives way when it is asked to, which is what [Experiment 48](../experiments/48-loops-give-way.md) added. `press` in `src/task.rs` looks at the workers that run native code, which `calculate` tells it. When such a worker has something waiting, a job in the pool, another ready task or a woken one, it presses the worker's `Wish`:

- **The first press asks the loop to leave.** The outermost loop of the kernel stops after its turn, its variables are written back, and the VM returns `YIELDED` with the instruction pointer at the `Loop`, so the next turn of the task enters the loop again. A `for` keeps its position in `Vm::left`. If the kernel then refuses, `Code::Loop` puts the rest of the range, or the list and the position, on the stack, as the start of the loop would have, and goes on at the loop's `ForNext`.
- **The second press asks for a pause.** A loop inside the loop, or a function that it calls, cannot leave: what the outer ones are doing is in registers and on the stack. It calls `pause`, which runs each waiting task for one turn on top of the paused calculation and then returns to it.

A paused calculation goes on only when what runs on top of it has returned, so nothing long may start there. `Vm::native_loop` asks `paused()`: a loop that can leave runs and is asked to leave like any other, and one that could only pause is put off until the worker is back at the bottom. So a task with such a loop still waits for the calculation it met, as every task did before. A second calculation on the same worker is the only thing that waits this way.

Two threads call `press`. The one that spawns a task and finds no idle worker, or wakes a task whose worker is in native code, presses twice at once, but not if it was done less than a millisecond ago (`TICK`), or a program that sends a million small messages would do little else than enter loops. For everything else there is the thread `khipu-clock`, which presses once every `TICK` for as long as a worker runs native code. Nothing depends on it being on time: when every core is busy the system may wake it 10 ms late.

`turn` clears the wish before each task, so a press meant for one task does not reach the next by more than chance, and a press too many costs one entry into the loop.

```js
fn crunch(limit: number, out: channel) {
    let total = 0
    let i = 0
    while i < limit {
        total = total + i % 7
        i = i + 1
    }
    send(out, total)
}

let out = channel()
for _ in range(4) {
    spawn(crunch, 1000000, out)
}
let sum = 0
for _ in range(4) {
    sum = sum + receive(out)
}
print(sum)
```

```output
11999988
```

Each task's `while` loop runs as a kernel on its worker. The function as a whole stays on the bytecode, since a preemptive VM never enters a function kernel, and its `send` queues the value for the top level's `receive` as described in [Waiting on a channel](#waiting-on-a-channel).

## Loops woven together

A loop that waits for its own last result in every turn leaves most of the core idle. When tasks of one function wait in the queue, a worker runs the same loop of two or four of them in one kernel, and all of them take little longer than one. [Experiment 31](../experiments/31-weave-copies.md) has the measurements. [The chapter on native code](jit.md#woven-loops) says which loops qualify and what the kernel looks like; this is what the worker does.

1. A task comes to `Code::Loop` with `Vm::meets` set, and `native::weaves` says that the loop is worth it. The VM saves the frame one instruction back, as for a blocking built-in, and returns `MEETS`. The worker puts the task in `waiting`.
2. When nothing is ready, `Pool::partner` may take one more job from the front of the queue. It must be of the same function, no worker may be idle, and more jobs must be queued than workers are on their way to fetch one (`coming`). A third or fourth task is taken only if there are at least as many jobs left as workers, so that a short queue is shared out. The new task runs on the bytecode until it comes to the loop too, blocks or ends.
3. `weave` takes the tasks in `waiting` that are at the same loop as the first, two or four of them or the first alone, and `Vm::weave` runs them. It reads each task's variables from its frame and writes them back afterwards. No task's code runs meanwhile, so nothing in `World` or on the tape of a recording changes. A task that is at its loop is live and not blocked. With three at one loop, the one that is left over keeps its place in `waiting`. Put at the front, as it once was, it would be the first of the next round too, and a task at another loop behind it would never run.
4. The kernel returns when one of the loops ends, or after a round of 100,000 turns. A task whose loop has ended goes on behind the loop. The others are at the head of their loop with their variables as they are, which is all the state such a loop has. They come to `Code::Loop` again and can be woven with somebody else.

The rounds are why a loop that never ends does not hold the tasks it was woven with. A task that is the only one on its worker while the queue is empty has nobody to wait for, and after four rounds alone it runs its loop as an ordinary kernel, which [gives way](#loops-inside-tasks) when somebody comes. It then leaves the loop with all its state in its variables, so it can be woven the next time.

A task that is still at its loop when a partner's has ended is marked `outlived`: the tasks of this function are not equally long. If the last task to end is also the longest, sharing the core with others makes the program end later. Such a task gets another partner only when the queue is long and the loop is one of those that gain most.

## Reviewing a change to `src/task.rs`

A change to the scheduler is safe when every one of these still holds. Each comes from a bug that was found, or from the reasoning above.

- **Every increment of `blocked` is undone exactly once.** `wait_for` adds before it looks; the undo is `World::end`, called by the waiter as soon as it stops waiting and by `Waiter::woken`, and the first of the two counts. A new way to end a wait, a timeout for instance, must go through it and never touch `blocked` itself, or the count drifts and a later program reports a deadlock that is not there, or never reports a real one.
- **While a run is recorded, the tape's lock comes before both.** `spawn`, a `send` or `close` between tasks, and each attempt to receive hold the lock of `src/record.rs` from before they act until their line is written, so the order of the lines is the order things happened. `wait_for` lets it go before it sleeps. Nothing may take it while holding `World` or a channel.
- **Locks are taken `World` first, then a channel, never the other way.** `wait_for` holds the `World` lock while `take_or_wait` locks each channel. `push`, `seal` and `fail` collect their waiters under the channel's lock and call `woken`, which takes the `World` lock, only after letting the channel's go. A change that wakes a waiter while still holding a channel's lock can deadlock the scheduler itself.
- **Anything that can make `blocked >= live` true notifies `wake`.** Today that is a task blocking on a counted wait and a task finishing. Waking a waiter with no worker takes the `World` lock before notifying, as `Waiter::woken` does.
- **`live` goes up before a job is visible.** `enqueue` counts the task before pushing the job onto `POOL`. Swapping those two lets the top level see every live thing blocked while a job that could send is still queued.
- **A task is woken only on its own worker, and its inbox is read only after it is parked.** `wake` addresses the worker recorded in the `Waiter`, and the wake-up can reach the inbox before the task is parked; the worker parks the task before it next reads its inbox, so the wake-up is still found. Moving tasks between workers, or reading the inbox from another place, breaks that ordering.
- **A wait on anything fed from outside the program is not counted.** A new kind of `endpoint` gets this for free through `port`; a new way of waiting that is not a channel has to make the same decision.
- **State per program stays per program.** A new count or set belongs in `World`, reached through `program()` or the `Waiter`'s `Program`, not in a static. Issue #31 is what a process-wide count does to the test binary.
- **A blocking built-in can run twice.** The VM re-runs the whole call after `BLOCKED`, so a built-in must not do anything before it blocks that it would do again on resume.
- **Nothing new holds a worker without yielding.** A kernel, a long native call or a new loop gate decides how long a worker's other tasks wait. Native code gives way within about three ticks of the clock; a built-in that works for long does not.
- **Nothing holds `DESK` or a lock while a task runs.** `pause` calls `turn` from inside a task's native code, so whatever the outer `turn` still held would be taken twice.
- **A calculation runs on top of a paused one only if it can leave.** `Native::leaves` says so. A loop that pauses there would bury the one below it.
- **Whatever reads a global is in `Proto::globals`.** A task has no other globals. An instruction gets its slot from `Compiler::global`, which sees to it. Code in Rust that looks a global up by name, as the HTTP server does for `Request`, must pack that value as a root of its own.
- **A task in `waiting` is resumed soon.** It is live, so while it waits no deadlock is reported. `weave` runs as soon as nothing is ready, after a task that yields, and after `PATIENCE` tasks at the latest.
- **`coming` is the number of workers taken off `idle` by `enqueue` that have not looked at the queue yet.** Each takes itself off again when it wakes.
- **What crosses threads is a `Graph`.** A new kind of value needs a `Node` or `Slot` in `pack` and `unpack`, packed once per address so sharing and cycles survive. An `Rc` must never reach a `Slot`.

The tests that pin this behaviour are in `src/task/tests.rs` (`runs_tasks_that_talk_over_channels` includes the deadlock cases, `a_copied_function_takes_only_the_globals_it_reaches` and `a_task_finds_every_global_its_functions_use` the two sides of what a task gets, `a_closed_channel_drains_then_gives_none`, `a_task_waiting_on_a_channel_is_named_when_the_program_ends`), `src/interpreter/tests.rs` (`tasks_take_turns_inside_deep_recursion`), `src/native/tests.rs` (`native_loops_run_inside_spawned_tasks_like_the_interpreter`) and `tests/cli.rs` (`a_kernel_fault_inside_a_spawned_task_is_the_task_error`, `a_program_that_ends_with_tasks_waiting_on_a_channel_names_them`). A change that alters a count or a wake-up should be run with the whole library suite many times under load, as #31 was, since the races it guards against do not show in a single run.
