use skyctl_core::{sim::SimSky, CameraDriver};
fn main() {
    let d = skyctl_camera::simulator::SimulatorDriver::new(SimSky::default());
    let mut cam = d.open("sim0").unwrap();
    cam.set_control("sim_scene", 0.0).unwrap();
    cam.set_control("sim_exposure_us", 2000.0).ok();
    for (i, p) in [0.0, 0.2, 0.35, 0.45, 0.5, 0.55, 0.7, 1.0].iter().enumerate() {
        cam.set_control("sim_eclipse", *p).unwrap();
        let f = cam.capture(std::time::Duration::from_secs(2)).unwrap();
        let (w, h) = (f.width as usize, f.height as usize);
        let mut out = format!("P5\n{} {}\n255\n", w / 4, h / 4).into_bytes();
        for y in (0..h).step_by(4) { for x in (0..w).step_by(4) { out.push(((f.pixel(x as u32, y as u32) as u32) >> 8).min(255) as u8); } }
        std::fs::write(format!("/tmp/ecl_{i}.pgm"), out).unwrap();
    }
}
