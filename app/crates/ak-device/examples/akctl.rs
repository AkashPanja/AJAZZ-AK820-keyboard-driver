//! Developer tool: `akctl status` | `akctl gradient` | `akctl static-red`
use ak_protocol as p;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let api = hidapi::HidApi::new()?;
    let info = ak_device::find(&api).ok_or(ak_device::Error::NotFound)?;
    println!("{info:?}");
    let kb = ak_device::Keyboard::open(&api, info)?;
    let base = p::LightSettings { mode: 24, brightness: 5, speed: 4, direction: 0, colour_index: 7 };
    match std::env::args().nth(1).as_deref() {
        Some("gradient") => println!("{:?}", kb.apply_custom(&p::gradient::render(&Default::default()), &base)?),
        Some("static-red") => println!("{:?}", kb.apply_effect(&p::LightSettings { mode: 7, colour_index: 0, ..base })?),
        _ => println!("{:?}", kb.status()?),
    }
    Ok(())
}
