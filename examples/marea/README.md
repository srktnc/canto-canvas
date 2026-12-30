# Marea

![Marea running in Canto Canvas](../../docs/marea.png)

Run `cargo run --release --locked -p canto-canvas --example marea` from the repository root.

Choose Ege, Kanyon or Orman to change the inks. Drag the three sliders to adjust wave height, line density and paper grain. Toggle **Hareket** to animate the print, **Yeni varyasyon** to change the composition or **Sıfırla** to restore the first print. **PNG kaydet** writes a 1200 × 1500 image of the current print to the user's Downloads directory when available, otherwise the current directory. It picks an unused filename.

## Source

- [Marea.rjx](Marea.rjx) declares state, computed palette conditions, two-way bindings, click handlers and scoped CSS.
- [main.rs](main.rs) routes input and paints the poster, custom controls and export.
- [tide.wgsl](tide.wgsl) generates the wave layers and print texture on the GPU.

The example includes generated Rust for a single-command build. After editing the RJX file, regenerate the view and check it against the compiler output.

```sh
cargo run --locked -p canto-cli --bin canto -- check examples/marea/Marea.rjx --json
cargo run --locked -p canto-cli --bin canto -- rjx examples/marea/Marea.rjx > target/marea-view.rs
cp target/marea-view.rs examples/marea/view.rs.in
cargo test --locked -p canto-canvas --example marea -- --include-ignored
```

Use `-- --snapshot screen.png` or `-- --poster print.png` on the run command for offscreen output. The explicit paths are overwritten.
