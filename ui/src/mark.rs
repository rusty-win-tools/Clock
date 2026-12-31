type Segment = (i16, i16, i16, i16);

pub(super) fn design(_name: &str) -> ([u8; 3], &'static [Segment]) {
    let color = [255, 186, 110];
    let lines: &[Segment] = &[
        (13, 33, 15, 24),
        (15, 24, 23, 17),
        (23, 17, 32, 15),
        (32, 15, 41, 17),
        (41, 17, 49, 24),
        (49, 24, 51, 33),
        (51, 33, 49, 42),
        (49, 42, 41, 49),
        (41, 49, 32, 51),
        (32, 51, 23, 49),
        (23, 49, 15, 42),
        (15, 42, 13, 33),
        (32, 23, 32, 34),
        (32, 34, 41, 39),
        (10, 18, 19, 10),
        (45, 10, 54, 18),
        (16, 51, 20, 47),
        (44, 47, 48, 51),
    ];
    (color, lines)
}

pub fn pixels(name: &str) -> Vec<u8> {
    let (color, lines) = design(name);
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let (x, y) = (x as f32, y as f32);
            let outside = (x - x.clamp(14., 49.)).hypot(y - y.clamp(14., 49.)) > 14.;
            let distance = lines
                .iter()
                .map(|&(x1, y1, x2, y2)| {
                    let (a, b) = (x - x1 as f32, y - y1 as f32);
                    let (dx, dy) = ((x2 - x1) as f32, (y2 - y1) as f32);
                    let p = ((a * dx + b * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                    (a - dx * p).hypot(b - dy * p)
                })
                .fold(64., f32::min);
            let coverage = (2.65 - distance).clamp(0., 1.);
            for (bg, fg) in [17u8, 26, 40].iter().zip(color) {
                pixels.push((*bg as f32 * (1. - coverage) + fg as f32 * coverage) as u8);
            }
            pixels.push(if outside { 0 } else { 255 });
        }
    }
    pixels
}
