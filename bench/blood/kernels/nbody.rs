//! `nbody` of the Computer Language Benchmarks Game, step for step as `nbody/main.blood` of blood-benchmarks.
const SOLAR_MASS: f64 = 4.0 * 3.141592653589793 * 3.141592653589793;
const DAYS: f64 = 365.24;

struct System {
    x: [f64; 5],
    y: [f64; 5],
    z: [f64; 5],
    vx: [f64; 5],
    vy: [f64; 5],
    vz: [f64; 5],
    mass: [f64; 5],
}

fn system() -> System {
    System {
        x: [0.0, 4.84143144246472090e+00, 8.34336671824457987e+00, 1.28943695621391310e+01, 1.53796971148509165e+01],
        y: [0.0, -1.16032004402742839e+00, 4.12479856412430479e+00, -1.51111514016986312e+01, -2.59193146099879641e+01],
        z: [0.0, -1.03622044471123109e-01, -4.03523417114321381e-01, -2.23307578892655734e-01, 1.79258772950371181e-01],
        vx: [
            0.0,
            1.66007664274403694e-03 * DAYS,
            -2.76742510726862411e-03 * DAYS,
            2.96460137564761618e-03 * DAYS,
            2.68067772490389322e-03 * DAYS,
        ],
        vy: [
            0.0,
            7.69901118419740425e-03 * DAYS,
            4.99852801234917238e-03 * DAYS,
            2.37847173959480950e-03 * DAYS,
            1.62824170038242295e-03 * DAYS,
        ],
        vz: [
            0.0,
            -6.90460016972063023e-05 * DAYS,
            2.30417297573763929e-05 * DAYS,
            -2.96589568540237556e-05 * DAYS,
            -9.51592254519715870e-05 * DAYS,
        ],
        mass: [
            SOLAR_MASS,
            9.54791938424326609e-04 * SOLAR_MASS,
            2.85885980666130812e-04 * SOLAR_MASS,
            4.36624404335156298e-05 * SOLAR_MASS,
            5.15138902046611451e-05 * SOLAR_MASS,
        ],
    }
}

fn offset_momentum(s: &mut System) {
    let (mut px, mut py, mut pz) = (0.0, 0.0, 0.0);
    for i in 0..5 {
        px += s.vx[i] * s.mass[i];
        py += s.vy[i] * s.mass[i];
        pz += s.vz[i] * s.mass[i];
    }
    s.vx[0] = -px / SOLAR_MASS;
    s.vy[0] = -py / SOLAR_MASS;
    s.vz[0] = -pz / SOLAR_MASS;
}

fn energy(s: &System) -> f64 {
    let mut e = 0.0;
    for i in 0..5 {
        e += 0.5 * s.mass[i] * (s.vx[i] * s.vx[i] + s.vy[i] * s.vy[i] + s.vz[i] * s.vz[i]);
        for j in i + 1..5 {
            let (dx, dy, dz) = (s.x[i] - s.x[j], s.y[i] - s.y[j], s.z[i] - s.z[j]);
            e -= (s.mass[i] * s.mass[j]) / (dx * dx + dy * dy + dz * dz).sqrt();
        }
    }
    e
}

fn advance(s: &mut System, n: u64, dt: f64) {
    let (mut x, mut y, mut z, mut vx, mut vy, mut vz) = (s.x, s.y, s.z, s.vx, s.vy, s.vz);
    let mass = s.mass;
    for _ in 0..n {
        for i in 0..5 {
            let (xi, yi, zi, mi) = (x[i], y[i], z[i], mass[i]);
            for j in i + 1..5 {
                let (dx, dy, dz) = (xi - x[j], yi - y[j], zi - z[j]);
                let squared = dx * dx + dy * dy + dz * dz;
                let mag = dt / (squared * squared.sqrt());
                let (mjm, mim) = (mass[j] * mag, mi * mag);
                vx[i] -= dx * mjm;
                vy[i] -= dy * mjm;
                vz[i] -= dz * mjm;
                vx[j] += dx * mim;
                vy[j] += dy * mim;
                vz[j] += dz * mim;
            }
        }
        for i in 0..5 {
            x[i] += dt * vx[i];
            y[i] += dt * vy[i];
            z[i] += dt * vz[i];
        }
    }
    (s.x, s.y, s.z, s.vx, s.vy, s.vz) = (x, y, z, vx, vy, vz);
}

fn main() {
    let n = std::env::args().nth(1).map_or(5_000_000, |n| n.parse().expect("a number"));
    let mut s = system();
    offset_momentum(&mut s);
    let before = energy(&s);
    advance(&mut s, n, 0.01);
    print!("{before:.9}\n{:.9}\n", energy(&s));
}
