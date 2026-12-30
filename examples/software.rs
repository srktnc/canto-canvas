use canto_canvas::ui::Ui;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args_os()
        .nth(1)
        .ok_or("pass a destination PNG path")?;
    let mut ui = Ui::parse(
        include_str!("host/hud.ui"),
        &canto_canvas::shadcn::DARK.application(include_str!("host/hud.css")),
    )?;
    let bytes = ui.software_png(340, 144, 2., std::time::Duration::ZERO)?;
    std::fs::write(output, bytes)?;
    Ok(())
}
