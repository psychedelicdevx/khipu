const N = 50

class Particle {
    constructor(x, y, vx, vy) {
        this.x = x
        this.y = y
        this.vx = vx
        this.vy = vy
    }
}

const particles = []
let i = 0
while (i < 2000) {
    particles.push(new Particle(i % 1000, (i * 7) % 1000, i % 7 - 3, i % 5 - 2))
    i = i + 1
}

let step = 0
while (step < N) {
    for (const p of particles) {
        p.x = p.x + p.vx
        p.y = p.y + p.vy
        if (p.x < 0 || p.x > 1000) {
            p.vx = -p.vx
        }
        if (p.y < 0 || p.y > 1000) {
            p.vy = -p.vy
        }
    }
    step = step + 1
}

let total = 0
for (const p of particles) {
    total = total + p.x + p.y
}
console.log(total)
