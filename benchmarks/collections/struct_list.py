N = 50


class Particle:
    __slots__ = ("x", "y", "vx", "vy")

    def __init__(self, x, y, vx, vy):
        self.x = x
        self.y = y
        self.vx = vx
        self.vy = vy


particles = []
i = 0
while i < 2000:
    particles.append(Particle(i % 1000, (i * 7) % 1000, i % 7 - 3, i % 5 - 2))
    i = i + 1

step = 0
while step < N:
    for p in particles:
        p.x = p.x + p.vx
        p.y = p.y + p.vy
        if p.x < 0 or p.x > 1000:
            p.vx = -p.vx
        if p.y < 0 or p.y > 1000:
            p.vy = -p.vy
    step = step + 1

total = 0
for p in particles:
    total = total + p.x + p.y
print(total)
