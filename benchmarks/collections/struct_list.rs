const N: i64 = 50;

struct Particle {
    x: i64,
    y: i64,
    vx: i64,
    vy: i64,
}

fn main() {
    let mut particles = Vec::new();
    for i in 0..2000i64 {
        particles.push(Particle {
            x: i % 1000,
            y: (i * 7) % 1000,
            vx: i % 7 - 3,
            vy: i % 5 - 2,
        });
    }
    for _ in 0..N {
        for p in particles.iter_mut() {
            p.x += p.vx;
            p.y += p.vy;
            if p.x < 0 || p.x > 1000 {
                p.vx = -p.vx;
            }
            if p.y < 0 || p.y > 1000 {
                p.vy = -p.vy;
            }
        }
    }
    let mut total = 0i64;
    for p in &particles {
        total += p.x + p.y;
    }
    println!("{}", total);
}
