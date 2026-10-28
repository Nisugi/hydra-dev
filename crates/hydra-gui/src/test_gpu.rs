//! One graphics device for every picture a test program takes, each test
//! given a renderer of its own on it. Devices made and dropped by tests
//! running at once crash the graphics driver now and then, an access
//! violation that ends the whole program; the one device here is made once
//! and kept until the program ends.

use std::sync::OnceLock;

use eframe::egui_wgpu::{self, WgpuConfiguration, WgpuSetup, WgpuSetupExisting};
use egui_kittest::wgpu::WgpuTestRenderer;

/// A renderer of its own for one test's pictures, on the program's one
/// device: `Harness::builder().renderer(renderer())` rather than `.wgpu()`.
///
/// # Panics
///
/// No graphics device can be made.
#[must_use]
pub fn renderer() -> WgpuTestRenderer {
    static DEVICE: OnceLock<WgpuSetupExisting> = OnceLock::new();
    let existing = DEVICE.get_or_init(|| {
        let setup = egui_kittest::wgpu::default_wgpu_setup();
        let made = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime to make the device on")
            .block_on(async {
                let instance = setup.new_instance().await;
                let state = egui_wgpu::RenderState::create(
                    &WgpuConfiguration {
                        wgpu_setup: setup,
                        ..WgpuConfiguration::default()
                    },
                    &instance,
                    None,
                    egui_wgpu::RendererOptions::PREDICTABLE,
                )
                .await
                .expect("a graphics device");
                (instance, state)
            });
        let (instance, state) = made;
        WgpuSetupExisting {
            instance,
            adapter: state.adapter,
            device: state.device,
            queue: state.queue,
        }
    });
    WgpuTestRenderer::from_setup(WgpuSetup::Existing(existing.clone()))
}
