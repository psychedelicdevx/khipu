# 4. Values and garbage collection

This chapter describes how Khipu holds a value in memory and how it frees it: the `Value` enum, the forms a list can take, records and their shapes, struct instances, strings, how values are compared and printed, and the collector that frees what reference counting cannot. It rests on `src/value.rs` and `src/gc.rs`, with the instructions that make and change values in `src/vm.rs`. The rules a program sees are in [the reference's chapter on types](../reference/02-types.md), which says what is shared, how each kind prints and what `==` means. This chapter is about the machinery behind them, and ends with what to check when that machinery changes.

Two neighbours are covered elsewhere. How a value is copied to another task is under [What is copied](scheduler.md#what-is-copied) in the scheduler chapter, and how compiled code reads a list or an instance is in [the chapter on the JIT](jit.md).

## The value

```excerpt src/value.rs
pub enum Value {
    Number(f64),
    Bool(bool),
    None,
    Str(Rc<String>),
    Bytes(Rc<Vec<u8>>),
    List(Rc<RefCell<List>>),
    Record(Rc<RefCell<Record>>),
    Function(Rc<Closure>),
    Native(&'static Native),
    Cell(Cell),
    StructDef(Rc<StructDef>),
    Instance(Rc<Instance>),
    EnumDef(Rc<EnumDef>),
    Enum(Rc<EnumValue>),
    Channel(Arc<Channel>),
    Map(Rc<RefCell<Map>>),
    Set(Rc<RefCell<Set>>),
}
```

A `Value` is 16 bytes, which the test `values_stay_small` holds it to. Numbers, bools and `none` lie in the value itself, a built-in is a pointer to a static, and everything else is a counted pointer. Copying a `Value` on the VM's stack copies those 16 bytes and, for a pointer, adds 1 to a count. That is all `let b = a` does for a list, which is why both names see the same one.

Every counted pointer but the channel's is an `Rc`, whose count is not atomic, so a value belongs to the thread that made it. A channel is an `Arc`, since both ends of it are used from different threads.

What can be changed in place sits behind a `RefCell`: a list, a map, a set, a record, a cell, the fields of an instance and a module's globals. A string, a bytes value, a closure, a struct type, an enum type and an enum value have none, and never change once built. That division matters again when the collector has to break a cycle.

Two kinds are never seen by a program as such. A `Cell` is a variable that a closure captured: `Code::MakeCell` in `src/vm.rs` moves the local into one, and the function that declared the variable and every closure that captured it hold the same cell. `Globals`, which is not a `Value` at all, is the store of one module's globals, and every `Closure` holds the store of the module it was written in, beside its `Proto` and its captured cells.

## Lists

A `List` is one of four forms.

```excerpt src/value.rs
pub enum List {
    Values(Vec<Value>),
    Numbers(Vec<f64>),
    Bools(Vec<bool>),
    Range(i64, i64),
}
```

`Numbers` and `Bools` hold their items without a tag, 8 bytes and 1 byte each instead of 16. `Range` holds only its two ends, so `len(range(100000000000))` allocates no items, and a `for` loop on the bytecode asks a range for one item at a time through `List::get`. The form is not visible to a program: `len`, indexing, printing and `==` all go through `len`, `get` and `iter`, which answer the same for each.

`List::from_values` picks the form when a list is built from its items: all numbers gives `Numbers`, all bools gives `Bools`, anything else `Values`. An empty list is `Numbers`, and the first `push` decides again:

```excerpt src/value.rs
    pub fn push(&mut self, value: Value) {
        match (&mut *self, &value) {
            (List::Numbers(items), Value::Number(n)) => items.push(*n),
            (List::Bools(items), Value::Bool(b)) => items.push(*b),
            (List::Numbers(items), Value::Bool(b)) if items.is_empty() => {
                *self = List::Bools(vec![*b]);
            }
            (List::Values(items), _) => items.push(value),
            _ => self.widen().push(value),
        }
    }
```

`widen` rewrites the list as `Values`, one `Value` per item, and `push`, `set` and `insert` call it when the new item does not fit the form. It costs the length of the list, once: nothing narrows a list again, even when the item that did not fit is removed. A range has no items to change, so any change to one widens it first, including a `push` of a number, and `pop` and `remove` too. A widened range becomes `Values`, not `Numbers`.

```js
let r: list = range(3)
print(r == [0, 1, 2], len(range(100000000000)))
push(r, "x")
r[0] = true
print(r, len(range(5, 2)))
```

```output
true 100000000000
[true, 1, 2, "x"] 0
```

The ends of a range are `i64`. `range` refuses a bound that is not whole, a larger one is cut to what an `i64` holds, and `List::len` subtracts with `saturating_sub`, so a range as wide as `range(-9e18, 9e18)` in Rust's notation has a length and not an overflow, which is finding 10d in [the audit](../docs/audit.md).

`List::visit`, which the collector uses, looks only inside `Values`. No other form can hold a pointer, so a list of a million numbers costs a collection no more than an empty one.

A `for` loop over a list holds the list itself, not a copy, and a counter. `Code::ForNext` borrows it for one `get` and lets go before the body runs, so a body that pushes to the list it walks sees the new items. A `for` over a string first builds a list with one string per character.

## Records and shapes

A record is a `Shape`, the list of its field names, and a `Vec` of values in the same order. The names are counted and shared:

```excerpt src/value.rs
pub type Shape = Rc<[Rc<str>]>;

pub struct Record {
    pub shape: Shape,
    pub values: Vec<Value>,
}
```

The compiler makes one shape for each record literal in the source and keeps it in `Proto::shapes`. Every record that literal builds points at that one shape and owns only its values. A record made elsewhere, by `Record::from_fields`, such as one parsed or received from a channel, gets a shape of its own. A shape is never changed, and no field can be added to a record, so setting a field is always a store into `values`.

Shapes are compared by address, not by content: two literals with the same names in the same order have two shapes. Nothing depends on equal records having equal shapes. `equal` looks up each name of one record in the other.

What the address is for is the `FieldCache`. Each instruction of a `Proto` has one, holding the last shape it met and the offset the name had there:

```excerpt src/value.rs
    pub fn position(&self, shape: &Shape, name: &str) -> Option<usize> {
        if let Some((cached, at)) = &*self.0.borrow()
            && Rc::ptr_eq(cached, shape)
            && &*shape[*at as usize] == name
        {
            return Some(*at as usize);
        }
        charge(shape.len());
        let at = shape.iter().position(|field| &**field == name)?;
        *self.0.borrow_mut() = Some((Rc::clone(shape), at as u32));
        Some(at)
    }
```

On a hit the field is found without walking the names. On a miss they are walked and the cache is replaced, so an instruction that meets two shapes in turn misses every time and still gives the right answer. `charge` adds the walk to the count of work that `khipu test` compares with a function's `costs`. The comparison of the name is there because `record[key]` runs through the same function with a different name each time. `FieldCache::constant` leaves it out, and is called only for `value.field` and `value.field(...)`, where the name is part of the instruction. The cache holds a counted pointer to the shape, so the address it compares cannot be freed and given to another shape while it is cached. The audit gives the gain when shapes and caches came in: `records` from 197 to 160 ms and `record_access` from 365 to 209 ms, both on the bytecode.

## Maps and sets

Both are a `Table` from `src/map.rs`, a map with a value beside each key and a set with nothing there. The entries stand in one vector in the order they were added, which is the order a loop, `keys` and printing follow. Beside them is a table of 8-byte slots, at most three quarters full, each with the upper half of a key's hash and the place of its entry. A key is looked for from the slot its hash names up to the next empty one, and the entry is only compared when the half hashes agree.

Removing a key leaves a hole in the entries and moves the slots after it back, so no slot is ever marked as deleted. When more than half of the entries are holes they are closed up.

The hash is SipHash with a secret drawn when the process starts, so someone who sends keys to a server cannot choose ones that all land in the same slot. Nothing a program sees depends on the secret. Keys are only values that cannot change, and they cannot be part of a cycle, so the collector tracks maps for the sake of their values and does not track sets at all.

## Struct instances

A `StructDef` holds the struct's name, its field names, which are optional, and its methods. An `Instance` is a counted pointer to its `StructDef` and a vector of field values in the order of the declaration. The field names of the `StructDef` have the type of a `Shape` and serve as one, so instances use the same caches.

An instance can be lazy. `Instance::lazy` takes a function that makes a field from its name, fills the vector with `none`, and keeps a 64-bit mask of the fields not made yet. `Instance::field` makes the field it is asked for and clears its bit. `fields` and `fields_mut`, which show every field, make all that are missing first. A struct with more than 64 fields does not fit the mask and has its fields made at once. The one user is `build_request` in `src/http/request.rs`, so a handler that reads only `request.path` never builds the headers or the body.

`made_fields` returns the vector as it is, without making anything. The collector uses it, and has to: making a field can build a record, which is tracked, and tracking can start a collection.

## Strings and bytes

A string is an `Rc<String>`, UTF-8 text, and bytes are an `Rc<Vec<u8>>`. The same operations on bytes go straight to the place, but a character takes one to four bytes, so `len`, `text[i]` and `text.slice(a, b)` have to walk the text to turn a count of characters into a byte.

So that a loop over the positions of a text does not walk it again on every turn, each thread keeps what it found out about the last four texts of more than 64 bytes, in `src/places.rs`: how many characters the text has, once `len` or a position from the end has counted them, and at which byte every 64th character begins, as far as someone has asked. The first question about a place in a text walks from the start and keeps nothing but that it was asked, so that a loop over more than four texts, where nothing is ever used again, pays only for the walk. From the second on, a question starts from the nearest place kept and walks at most 63 characters. When the count equals the bytes, every character is one byte, and the position is the byte.

What is kept holds the text by a `Weak`, which is what makes it safe to believe. The block of a string that was freed is not given out again while a `Weak` points to it, so the same address is the same string. And `Rc::make_mut`, the only way to change a string that is a value, moves the text out of a block that has one. `append_text` takes the entry out first and puts it back with the new characters counted, so a loop that asks for the `len` of the text it is building still appends in place, and still reads only what is new.

A program cannot change a string, but the runtime does when nobody can tell. `+` calls `Rc::make_mut` on its left side: if this is the only pointer to the string, the right side is appended in place, and otherwise the text is copied first. `text = text + part` compiles to an update that does the same on the variable itself, and `text = text + a + b` joins the parts first and then does so too, so building a string in a loop appends to one buffer.

```js
let a = "ab"
let b = a
a = a + "c"
a = a + "d"
print(a, b)
```

```output
abcd ab
```

The first `+` copies, since `b` shares the text. The second appends.

The VM also keeps one string aside. When it drops values from its stack and finds a string that nothing else points to, with a capacity of at most `SPARE_CAPACITY`, 4096 bytes, it puts it in `spare`, and the next string interpolation takes that buffer instead of allocating one, unless that buffer is more than four times the size the text is expected to need.

## Comparing

`equal` returns `Some(true)`, `Some(false)`, or `None` for two values that cannot be compared, such as a number and a string or two functions. `compare_equal` is `equal` for the `==` operator and `assert_eq`; `binary` turns its `None` into the error `cannot use '==' on number and string`. Inside a list, record, instance or enum value `None` counts as not equal, so `[1] == ["a"]` is `false`.

Two lists, two records, two instances and two enum values at the same address are equal without a look inside. That is why a list holding a `NaN` equals itself while `0 / 0 == 0 / 0` does not.

A list can contain itself, so `equal` needs an end. Each call enters a `Nesting`, a guard that adds 1 to a thread-local depth and takes it off when dropped:

```excerpt src/value.rs
    pub fn enter() -> Option<Nesting> {
        let depth = DEPTH.get();
        if depth >= MAX_DEPTH {
            TOO_DEEP.set(true);
            return None;
        }
        DEPTH.set(depth + 1);
        Some(Nesting)
    }
```

`MAX_DEPTH` is 200. A comparison that goes deeper returns `None`, which the level above reads as not equal, and the walk ends there. The answer would be a guess, so the guard also sets `TOO_DEEP`. `compare_equal` clears that flag before it starts and turns it into an error afterwards:

```js
let a: list = []
push(a, a)
let b: list = []
push(b, b)
print(a, a == a)
print(a == b)
```

```error
error[K404]: cannot compare values nested more than 200 levels deep, does one contain itself?
 --> main.kp:6
  |
6 | print(a == b)
  | ^^^^^^^^^^^^^
```

A difference found before the walk gets that deep ends it, and the answer is a plain `false`. The `contains` and `index_of` of a list call `equal` and not `compare_equal`, so for them an item nested too deep to compare is an item that does not match.

`to_json` in `src/http.rs` and `param` in `src/postgres/types.rs`, which writes a list as a database array, enter the same `Nesting` and report their own errors when it refuses.

## Printing

`Display` writes a value the way `print` shows it, and `Debug` differs only for a string, which it puts in quotes and escapes. A container writes its items with `Debug`, which gives the quotes inside a list and none around a string printed on its own.

Two guards keep it finite. `Nesting` stops it at 200 levels, where a list, record, instance or enum value is written as `...` and anything else as usual. Before that, `Showing::enter` keeps a stack of the addresses of the lists, records and instances being written right now, and one that is already on it is written as `...`:

```js
let team: record = { name: "core", lead: none }
let lead = { name: "ana", team: team }
team.lead = lead
print(team)
print([team.name, team.name], [[1], [1]])
```

```output
{name: "core", lead: {name: "ana", team: ...}}
["core", "core"] [[1], [1]]
```

An address leaves the stack when its value has been written, so a list that appears twice side by side is written twice. An enum value is not on the stack. It cannot be changed after it is made, so a cycle through one also goes through a list, record or instance, and is stopped there.

`write_number` writes a whole number below 10<sup>15</sup> digit by digit and leaves the rest, negative zero included, to Rust's own formatting. Interpolation and native code call the same function, so a number reads the same wherever it is written.

## When a value is freed

Most values are freed by their count. When the last `Rc` to a list goes, the list is dropped on the spot, and with it one count from everything it held. No collection is involved and there is no pause to wait for.

What a count cannot free is a cycle. Two records that point at each other each keep the other's count at 1 after the program has forgotten both. Recursive functions make cycles without a program noticing: an inner function that calls itself captures the cell of its own name, and the cell holds the closure. So do modules: a global function is held by its module's globals, and holds them.

`src/gc.rs` finds those. It does not replace the counts, it reads them.

### What is tracked

Each thread has a `Heap` in a thread-local: `objects`, a list of weak pointers, `since`, the weight of the objects tracked since the last collection, `threshold`, the number at which the next one runs, and `prune_at`, the length of `objects` at which it is next pruned.

```excerpt src/gc.rs
pub enum Tracked {
    List(Weak<RefCell<List>>),
    Record(Weak<RefCell<Record>>),
    Instance(Weak<Instance>),
    Closure(Weak<Closure>),
    Enum(Weak<EnumValue>),
    Struct(Weak<StructDef>),
    Cell(Weak<RefCell<Value>>),
    Globals(Weak<RefCell<Globals>>),
    Map(Weak<RefCell<Map>>),
}
```

These are the kinds that can hold another value. Each has one constructor in `src/value.rs` that makes the `Rc` and calls `gc::track`: `Value::from_list`, `shaped`, `instance`, `closure`, `enumeration`, `struct_def` and `cell`, and `Globals::store`. A list is tracked whatever its form, since a list of numbers can be widened later. Strings, bytes, enum types and built-ins hold no values and are not tracked.

Channels are not tracked either. Values in a channel's queue are packed copies, which hold no `Rc`, so no cycle of this heap can pass through one. They can hold channels, though: a channel sent into its own queue and never received keeps itself alive through its `Arc`, and nothing frees it.

### Pruning and collecting

`track` is the only thing that starts either:

```excerpt src/gc.rs
        heap.objects.push(object);
        heap.since += weight;
        if heap.objects.len() >= heap.prune_at {
            heap.objects.retain(Tracked::alive);
            heap.prune_at = next_prune(heap.objects.len());
        }
        heap.since >= heap.threshold
```

A **prune** runs when `objects` has grown by half since the last prune or collection, and by at least `PRUNE_EVERY`, 4,096. It drops the entries whose object is already gone. It finds no cycles and frees no values. What it frees is memory: a weak pointer keeps the block its object lay in allocated after the object has been dropped, until the weak pointer goes too.

A **collection** runs when `since` reaches `threshold`, which is at least `MIN_THRESHOLD`, 32,768. An object weighs 1, and a module's globals 1 more for each place they have, used or not. Every spawned task makes such a store of a few KB, nearly always in a cycle with the functions in it, and counted as one object thousands of them would wait for the same collection.

Once there was no prune, and dead entries waited for the next collection. That was issue #32. The audit tells it under "The server reaches 1.5 GB": with 20 workers each making and dropping a handful of objects per request, hundreds of thousands of freed blocks were pinned at any moment and the allocator could not reuse their pages. Measured there over 150 seconds of `wrk -t4 -c100` on `/hello`, the prune took peak memory from 185 MB to 21 MB, with throughput at 139,705 requests a second before and 140,681 after.

### Finding a cycle

`collect` has no list of roots and does not look at the VM's stack. It asks a different question of each object: are there more pointers to it than the tracked objects account for?

1. It takes the `objects` list and upgrades every weak pointer, dropping the dead ones. The result, `live`, holds one `Rc` to each object.
2. It walks the children of every object and counts, in `internal`, how many pointers to each object come from other tracked objects.
3. An object with more strong pointers than that, not counting the one in `live`, is held from outside:

```excerpt src/gc.rs
        if live[root].strong_count() - 1 > internal[root] as usize {
            pending.push(root as u32);
        }
```

4. It marks each of those as it finds it, with everything reachable from it.
5. What is left unmarked is held only by other unmarked objects, and is garbage. `Live::clear` empties it, and dropping `live` lets the counts do the rest.

To get from a pointer to the object's place in `live`, `Places` keeps a table of `u32` that is at most half full, and compares addresses in `live` itself. Everything a collection sets aside is about 40 bytes for each object, as the list of weak pointers becomes `live` and then the list of survivors in the same memory. It was over 100 bytes with a `HashMap` and lists beside each other, more than many of the objects themselves: the peak of a program that keeps 300,000 records went from 86 to 66 MB, and its time from 49 to 34 ms.

```text
 let a = { next: none }                 r = { me: none }, r.me = r, r dropped

 stack --> a.record                          +--> r.record --+
                                             +---------------+
 strong - 1 = 1, internal = 0           strong - 1 = 1, internal = 1
 1 > 0: held from outside, marked       1 > 1 is false: not marked, cleared
```

"Outside" is anything the collector does not track: the VM's stack, a frame's closure, a constant, a Rust local in the middle of a built-in. None of them has to be registered. A pointer the walk does not know about can only make an object look held, so a mistake of that kind leaks and never frees something in use. It is also why `track` can collect while a value is still being made: the constructor's own `Rc` counts as outside.

The same holds for an object that is mutably borrowed when a collection runs. `children` uses `try_borrow` and skips it, so its children are not counted as held by it, and appear to be held from outside.

### Breaking it

`clear` empties a list, a map, a record, an instance and a module's globals, and sets a cell to `none`. It does nothing to a closure, an enum value or a struct type, which cannot be changed. It does not need to: they are complete when they are made, so a cycle can only have been closed by a later store into one of the kinds that can be changed, and clearing that one breaks it.

While `clear` runs, `live` still holds every object, so emptying one drops counts but frees no tracked object. They go when `live` is dropped, after the last `clear`.

At the end the survivors go back into `objects`, `since` becomes 0, and the next threshold is set from `work`, the weight of the objects marked plus the pointers followed:

```excerpt src/gc.rs
        heap.threshold = work.max(MIN_THRESHOLD);
```

### What it costs

A collection upgrades every object, builds a hash map from address to index, walks every pointer once to count, and walks those of the marked objects again to mark. It does this on the thread whose new object reached the threshold, and nothing else on that thread runs meanwhile. Since the next threshold is the work this one did, a program with a large live heap collects less often, in proportion.

The prune scales the same way. It reads one count for each entry in `objects`, live ones included, so it waits until the list has grown by half, and a program that builds up a very large number of objects and keeps them pays a cost in proportion to that number. The price is that dead entries can pin blocks for up to half as many objects as are kept, or 4,096 where few are, which is the server case the prune was made for.

### Threads and tasks

The heap is a thread-local, as an `Rc` requires, so each thread collects its own objects and no collection stops another thread. The tasks on one worker share its heap: an object made by one task can start the collection that frees a cycle left by another, and the walk covers what the parked tasks on that worker hold. Their stacks count as outside like any other. A thread that stops making objects stops collecting, and keeps the garbage it has until it makes more.

What a task receives was unpacked on its own thread by the constructors above, so it is tracked there.

Nothing collects at the end of a program. The process exits, and a cycle left then goes with it.

## Deep chains

Dropping a value drops what it holds, and that is a recursion in Rust: a record that holds a record that holds a record is freed one inside the other, a few stack frames per level. No limit of 200 applies here. The thread that runs the top level, a scheduler worker and a request worker each have a stack of 256 MiB (`STACK_SIZE` in `src/lib.rs`), and a chain long enough to pass that when its head is dropped aborts the process with Rust's `has overflowed its stack`, not with a Khipu error.

The collector does not have this problem with lists, records, instances and cells. Each is emptied while `live` holds the next, so a chain of them is freed one at a time. A chain of enum values is not cleared, and is dropped the recursive way.

## Reviewing a change to `src/value.rs` or `src/gc.rs`

A change here is safe when every one of these still holds.

- **Everything that can hold a value is tracked, once.** A new kind that holds a `Value` needs a `Tracked`, a `Live`, a constructor that calls `track`, and an arm in `heap_address`. Code outside `src/value.rs` goes through the constructors. An `Rc` made without `track` and held in a cycle is never freed.
- **`children` visits each pointer exactly once.** A pointer it misses leaks. One it reports twice, or reports without holding an `Rc`, raises `internal` above the truth, and an object in use is emptied under the program. This is the one mistake here that breaks a correct program, so a change to `children` needs a test like `keeps_what_is_still_in_use`.
- **`children` runs no code that makes values.** It reads `made_fields` and not `fields`. It gives the same answer in both walks only because nothing changes between them.
- **Every cycle passes through something `clear` empties.** A new kind that can be changed after it is made needs an arm in `clear`. If a closure, an enum value or a struct type became changeable, so would it.
- **`collect` does not hold `HEAP` while it drops values.** It takes the list out, works, and borrows the heap again at the end, where it appends whatever was tracked in between. A borrow across `drop(live)` would panic if a drop ever tracked something.
- **A list form is invisible.** A new form has to answer `len`, `get`, `push`, `set`, `pop`, `insert` and `remove` as `Values` would, and widen when it cannot. If it can hold a pointer, `List::visit` must show it. Code that matches on `List::Numbers` directly, as `src/native.rs` does, must have an answer for the others.
- **A shape is never changed.** `FieldCache` trusts an offset for as long as the address is the same. `constant` also trusts the name, and is right only where the name belongs to the instruction.
- **Every walk over nested values has an end.** A new one enters `Nesting` and says what happens when it refuses. One that returns an answer to a program checks `TOO_DEEP`, as `compare_equal` does, or decides that a wrong `false` is acceptable, as `contains` does.
- **`RefCell` borrows are short.** No borrow of a list, record or instance may be held while bytecode runs, or a program that changes what it is walking panics the runtime. Kernels do hold the lists they work on, under the rules in [the JIT chapter](jit.md).
- **`Value` stays 16 bytes.** A variant with more than a pointer in it makes every stack slot and every list larger.
- **A change to when `track` prunes or collects is measured twice.** Once with many threads that make and drop few objects, which is issue #32, and once with one thread that keeps many, which is where the prune costs most.

The tests that pin this behaviour are in `src/gc.rs` (`frees_cycles_a_program_leaves_behind`, `frees_a_record_that_holds_itself`, `keeps_what_is_still_in_use`, `prunes_less_often_as_more_is_kept`, `drops_the_entries_of_dead_objects_before_a_collection`), `src/value.rs` (`values_stay_small`), `src/interpreter/tests.rs` (`ranges_count_without_building_a_list`, `lists_of_one_kind_can_still_take_anything`, `one_field_access_serves_records_of_every_shape`, `a_field_site_keeps_each_shape_and_a_named_index_keeps_each_key`), `src/http/request.rs` (`a_request_is_spans_of_its_buffer_until_a_field_is_read`) and `tests/native_memory.rs` (`crossing_into_native_code_does_not_grow_memory`), which watches resident memory over half a million rounds.
