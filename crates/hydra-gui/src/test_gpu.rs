//! A renderer for one test's pictures, its own graphics device as
//! `.wgpu()` gives, that takes its turn: made, fed, drawn with and dropped
//! by one test at a time. Devices made and dropped by tests running at once
//! crash the graphics driver now and then, an access violation that ends
//! the whole program; and an OpenGL device, as a machine with no Vulkan
//! draws on, can be used from one thread at a time. One renderer is made
//! first and kept for the whole run: dropping the last device unloads the
//! graphics driver's libraries, and the next device made on another thread
//! then crashes inside the Vulkan loader.

use std::sync::{Mutex, MutexGuard, Once, PoisonError};

use egui_kittest::TestRenderer;
use egui_kittest::wgpu::WgpuTestRenderer;

/// The graphics' turn: held while a test makes, feeds, draws with or drops
/// its renderer.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A renderer of its own for one test's pictures, taking its turn:
/// `Harness::builder().renderer(renderer())` rather than `.wgpu()`.
#[must_use]
pub fn renderer() -> Turns {
    static KEPT: Once = Once::new();
    let _turn = turn();
    KEPT.call_once(|| std::mem::forget(WgpuTestRenderer::new()));
    Turns(Some(WgpuTestRenderer::new()))
}

/// A test's renderer that waits its turn for everything it does, its
/// dropping too.
pub struct Turns(Option<WgpuTestRenderer>);

impl TestRenderer for Turns {
    fn handle_delta(&mut self, delta: &egui::TexturesDelta) {
        let _turn = turn();
        if let Some(renderer) = &mut self.0 {
            renderer.handle_delta(delta);
        }
    }

    fn render(
        &mut self,
        ctx: &egui::Context,
        output: &egui::FullOutput,
    ) -> Result<image::RgbaImage, String> {
        let _turn = turn();
        self.0.as_mut().map_or_else(
            || Err("no renderer".to_owned()),
            |renderer| renderer.render(ctx, output),
        )
    }
}

impl Drop for Turns {
    fn drop(&mut self) {
        let _turn = turn();
        drop(self.0.take());
    }
}
