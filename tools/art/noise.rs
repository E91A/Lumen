pub fn random(x: i32, y: i32, seed: u32) -> f64 {
    let n = (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b) ^ seed;
    let n = (n ^ n >> 16).wrapping_mul(0x7feb352d);
    let n = (n ^ n >> 15).wrapping_mul(0x846ca68b);
    (n ^ n >> 16) as f64 / u32::MAX as f64
}

pub fn value(x: f64, y: f64, seed: u32) -> f64 {
    let (a, b) = (x.floor() as i32, y.floor() as i32);
    let smooth = |u: f64| u * u * (3. - 2. * u);
    let (tx, ty) = (smooth(x - a as f64), smooth(y - b as f64));
    let row = |k| random(a, k, seed) * (1. - tx) + random(a + 1, k, seed) * tx;
    row(b) * (1. - ty) + row(b + 1) * ty
}

pub fn fbm(mut x: f64, mut y: f64, seed: u32, n: u32) -> f64 {
    let (mut total, mut weight) = (0., 0.55);
    for octave in 0..n {
        total += (value(x, y, seed + octave * 937) - 0.5) * weight;
        x *= 2.09;
        y *= 2.07;
        weight *= 0.52;
    }
    total
}
