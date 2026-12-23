use std::hint::black_box;
use std::rc::Rc;
use std::time::Instant;

#[derive(Clone)]
enum Value {
    Number(f64),
    Text(Rc<String>),
    Object(Rc<Vec<Value>>),
}

struct Step {
    code: *const u8,
    inputs: [Value; 2],
    result: Value,
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.to_bits() == b.to_bits(),
        (Value::Text(a), Value::Text(b)) => Rc::ptr_eq(a, b) || a == b,
        (Value::Object(a), Value::Object(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}

fn median(mut times: Vec<f64>) -> (f64, f64, f64) {
    times.sort_by(f64::total_cmp);
    (times[times.len() / 2], times[0], times[times.len() - 1])
}

fn main() {
    let constants = vec![0u8; 1 << 16];
    let object = Rc::new(vec![Value::Number(1.0)]);
    let new = |n: usize| match n % 10 {
        0..5 => Value::Object(Rc::clone(&object)),
        5..8 => Value::Text(Rc::new(format!("a text of some length {}", n % 7))),
        _ => Value::Number(n as f64),
    };
    println!("a step is {} bytes", size_of::<Step>());
    for length in [30, 100, 1_000, 4_000] {
        let runs = 64;
        let kept: Vec<Vec<Step>> = (0..runs)
            .map(|_| {
                (0..length)
                    .map(|n| Step {
                        code: &raw const constants[n % constants.len()],
                        inputs: [new(n), new(n * 7 + 3)],
                        result: new(n * 3 + 1),
                    })
                    .collect()
            })
            .collect();
        let now: Vec<[Value; 2]> = (0..length).map(|n| [new(n), new(n * 7 + 3)]).collect();
        let (mut checking, mut reusing, mut recording, mut timer) = (vec![], vec![], vec![], vec![]);
        for _ in 0..9 {
            let turns = 2_000_000 / length;
            let per = |started: Instant| started.elapsed().as_nanos() as f64 / (turns * length) as f64;
            let started = Instant::now();
            for turn in 0..turns {
                let mut equal = 0;
                for (n, (step, inputs)) in kept[turn % runs].iter().zip(&now).enumerate() {
                    let code = &raw const constants[n % constants.len()];
                    equal += usize::from(
                        step.code == code
                            && same(&step.inputs[0], &inputs[0])
                            && same(&step.inputs[1], &inputs[1]),
                    );
                }
                assert_eq!(black_box(equal), length);
            }
            checking.push(per(started));
            let started = Instant::now();
            let mut stack = Vec::with_capacity(64);
            for turn in 0..turns {
                for (n, (step, inputs)) in kept[turn % runs].iter().zip(&now).enumerate() {
                    let code = &raw const constants[n % constants.len()];
                    if step.code == code
                        && same(&step.inputs[0], &inputs[0])
                        && same(&step.inputs[1], &inputs[1])
                    {
                        if stack.len() == 64 {
                            stack.clear();
                        }
                        stack.push(step.result.clone());
                    }
                }
                black_box(&stack);
            }
            reusing.push(per(started));
            let started = Instant::now();
            for _ in 0..turns {
                let run: Vec<Step> = now
                    .iter()
                    .enumerate()
                    .map(|(n, inputs)| Step {
                        code: &raw const constants[n % constants.len()],
                        inputs: inputs.clone(),
                        result: inputs[0].clone(),
                    })
                    .collect();
                black_box(&run);
            }
            recording.push(per(started));
            let started = Instant::now();
            for _ in 0..turns * length {
                black_box(Instant::now());
            }
            timer.push(per(started));
        }
        for (what, times) in [
            ("compare", checking),
            ("compare and take the old result", reusing),
            ("record a run", recording),
            ("read the clock", timer),
        ] {
            let (middle, low, high) = median(times);
            println!("{length:5} steps  {what:32} {middle:6.2} ns a step ({low:.2}-{high:.2})");
        }
    }
}
