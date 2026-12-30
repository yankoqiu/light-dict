//! Run `cargo run --example icons` after editing assets/light-dict.svg.
use image::{
    ExtendedColorType,
    codecs::ico::{IcoEncoder, IcoFrame},
};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
use std::{fs, fs::File};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let tree = usvg::Tree::from_str(
        include_str!("../assets/light-dict.svg"),
        &usvg::Options::default(),
    )?;
    let render = |size: u32| {
        let mut bitmap = Pixmap::new(size, size).unwrap();
        let scale = size as f32 / tree.size().width();
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut bitmap.as_mut(),
        );
        bitmap
    };
    render(1024).save_png("assets/light-dict.png")?;
    for (name, size) in [("Store", 50), ("Small", 44), ("Large", 150)] {
        render(size).save_png(format!("assets/{name}.png"))?;
    }
    let mut frames = Vec::new();
    for size in [16, 20, 24, 32, 40, 48, 64, 128, 256] {
        frames.push(IcoFrame::with_encoded(
            render(size).encode_png()?,
            size,
            size,
            ExtendedColorType::Rgba8,
        )?);
    }
    IcoEncoder::new(File::create("assets/light-dict.ico")?).encode_images(&frames)?;

    let tray: Vec<_> = render(32)
        .pixels()
        .iter()
        .flat_map(|p| {
            let p = p.demultiply();
            [p.red(), p.green(), p.blue(), p.alpha()]
        })
        .collect();
    fs::write("assets/tray.rgba", tray)?;
    let mark = tree.node_by_id("mark").unwrap();
    // When rendering a single group, compensate for the parent viewBox so
    // the toolbar gets only the wing, at its full target height.
    let bounds = mark.bounding_box();
    let canvas = mark.abs_bounding_box();
    let scale = 96. / bounds.height();
    let mut logo = Pixmap::new((scale * bounds.width()).ceil() as u32, 96).unwrap();
    let transform = Transform::from_scale(scale, scale)
        .pre_translate(canvas.x() - bounds.x(), canvas.y() - bounds.y());
    resvg::render_node(mark, transform, &mut logo.as_mut()).unwrap();
    logo.save_png("assets/wing.png")?;
    Ok(())
}
