// Build a palette for a night scene.
struct Swatch {
    name: &'static str,
    hue: u16,
}

fn spectrum() -> Vec<Swatch> {
    vec![
        Swatch { name: "Sea glass", hue: 164 },
        Swatch { name: "Blue hour", hue: 218 },
        Swatch { name: "Orchid", hue: 282 },
    ]
}

fn main() {
    for color in spectrum() {
        println!("{} at {} degrees", color.name, color.hue);
    }
}
