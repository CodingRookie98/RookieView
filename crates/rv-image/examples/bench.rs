use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: bench <path>")?;
    for i in 0..3 {
        let t = Instant::now();
        let out = rv_image::decode_path(std::path::Path::new(&path))?;
        println!(
            "run {}: {}x{} {} ms",
            i,
            out.width,
            out.height,
            t.elapsed().as_millis()
        );
    }
    Ok(())
}
