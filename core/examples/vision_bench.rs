fn main() {
    use rusty_core::vision::{find_template, GrayFrame, Template};
    use std::time::Instant;
    let w = 2560u32; let h = 1440u32;
    let mut data = vec![40u8; (w * h) as usize];
    for y in 0..h { for x in 0..w {
        let cx = (x / 320) * 37; let cy = (y / 240) * 53;
        data[(y * w + x) as usize] = 30 + ((cx + cy) % 200) as u8;
    }}
    let screen = GrayFrame::new(w, h, data);
    for size in [96u32, 192] {
        let tmpl = Template { name: "bench".to_string(), frame: screen.crop(1000, 600, size, size) };
        let t0 = Instant::now();
        let m = find_template(&screen, &tmpl, None, 0.85);
        println!("{}x{}: {:?} in {:.1} ms", size, size,
            m.map(|m| (m.x, m.y, (m.score * 100.0) as i32)),
            t0.elapsed().as_secs_f64() * 1000.0);
    }
}
