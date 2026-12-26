//! Connect a window with a renderer.
use crate::core::Color;
use crate::graphics::color;
use crate::graphics::compositor;
use crate::graphics::error;
use crate::graphics::{self, Shell, Viewport};
use crate::settings::{self, Settings};
use crate::{Engine, Renderer};

#[cfg(target_os = "linux")]
#[path = "desktop_output.rs"]
mod desktop_output;

/// A window graphics backend for iced powered by `wgpu`.
pub struct Compositor {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    format: wgpu::TextureFormat,
    alpha_mode: wgpu::CompositeAlphaMode,
    engine: Engine,
    settings: Settings,
}

/// A compositor error.
#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    /// The surface creation failed.
    #[error("the surface creation failed: {0}")]
    SurfaceCreationFailed(#[from] wgpu::CreateSurfaceError),
    /// The surface is not compatible.
    #[error("the surface is not compatible")]
    IncompatibleSurface,
    /// No adapter was found for the options requested.
    #[error("no adapter was found for the options requested: {0:?}")]
    NoAdapterFound(String),
    /// No device request succeeded.
    #[error("no device request succeeded: {0:?}")]
    RequestDeviceFailed(Vec<(wgpu::Limits, wgpu::RequestDeviceError)>),
}

impl From<Error> for graphics::Error {
    fn from(error: Error) -> Self {
        Self::GraphicsAdapterNotFound {
            backend: "wgpu",
            reason: error::Reason::RequestFailed(error.to_string()),
        }
    }
}

impl Compositor {
    /// Requests a new [`Compositor`] with the given [`Settings`].
    ///
    /// Returns `None` if no compatible graphics adapter could be found.
    pub async fn request<W: compositor::Window>(
        settings: Settings,
        compatible_window: Option<W>,
        shell: Shell,
    ) -> Result<Self, Error> {
        let instance = wgpu::util::new_instance_with_webgpu_detection(
            &wgpu::InstanceDescriptor {
                backends: settings.backends,
                flags: if cfg!(feature = "strict-assertions") {
                    wgpu::InstanceFlags::debugging()
                } else {
                    wgpu::InstanceFlags::empty()
                },
                ..Default::default()
            },
        )
        .await;

        log::info!("{settings:#?}");

        #[cfg(not(target_arch = "wasm32"))]
        if log::max_level() >= log::LevelFilter::Info {
            let available_adapters: Vec<_> = instance
                .enumerate_adapters(settings.backends)
                .iter()
                .map(wgpu::Adapter::get_info)
                .collect();
            log::info!("Available adapters: {available_adapters:#?}");
        }

        #[allow(unsafe_code)]
        let compatible_surface = compatible_window
            .and_then(|window| instance.create_surface(window).ok());

        let adapter_options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::from_env()
                .unwrap_or(wgpu::PowerPreference::HighPerformance),
            compatible_surface: compatible_surface.as_ref(),
            force_fallback_adapter: false,
        };

        let adapter =
            instance.request_adapter(&adapter_options).await.map_err(
                |_error| Error::NoAdapterFound(format!("{adapter_options:?}")),
            )?;

        log::info!("Selected: {:#?}", adapter.get_info());

        let (format, alpha_mode) = compatible_surface
            .as_ref()
            .and_then(|surface| {
                let capabilities = surface.get_capabilities(&adapter);

                let formats = capabilities.formats.iter().copied();

                log::info!("Available formats: {formats:#?}");

                let mut formats = formats.filter(|format| {
                    format.required_features() == wgpu::Features::empty()
                });

                let format = if color::GAMMA_CORRECTION {
                    formats.find(wgpu::TextureFormat::is_srgb)
                } else {
                    formats.find(|format| !wgpu::TextureFormat::is_srgb(format))
                };

                let format = format.or_else(|| {
                    log::warn!("No format found!");

                    capabilities.formats.first().copied()
                });

                let alpha_modes = capabilities.alpha_modes;

                log::info!("Available alpha modes: {alpha_modes:#?}");

                let preferred_alpha = if alpha_modes
                    .contains(&wgpu::CompositeAlphaMode::PostMultiplied)
                {
                    wgpu::CompositeAlphaMode::PostMultiplied
                } else if alpha_modes
                    .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
                {
                    wgpu::CompositeAlphaMode::PreMultiplied
                } else {
                    wgpu::CompositeAlphaMode::Auto
                };

                format.zip(Some(preferred_alpha))
            })
            .ok_or(Error::IncompatibleSurface)?;

        log::info!(
            "Selected format: {format:?} with alpha mode: {alpha_mode:?}"
        );

        #[cfg(target_arch = "wasm32")]
        let limits = [wgpu::Limits::downlevel_webgl2_defaults()
            .using_resolution(adapter.limits())];

        #[cfg(not(target_arch = "wasm32"))]
        let limits = [
            wgpu::Limits::default(),
            // Lower non-display requirements on retry, but keep the adapter's
            // supported resolution. A 1200x800 desktop at 225% needs 2700x1800.
            wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ];

        let limits = limits.into_iter().map(|limits| wgpu::Limits {
            max_bind_groups: 2,
            max_non_sampler_bindings: 2048,
            ..limits
        });

        let mut errors = Vec::new();

        for (index, required_limits) in limits.enumerate() {
            // Allow a desktop diagnostic run to exercise the real fallback
            // without inducing a device failure.
            #[cfg(not(target_arch = "wasm32"))]
            if index == 0
                && std::env::var_os("AUTO_OS_RQ_METRICS").is_some()
                && std::env::var_os("AUTO_OS_RQ_TEST_DOWNLEVEL").is_some()
            {
                continue;
            }
            let result = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    label: Some(
                        "iced_wgpu::window::compositor device descriptor",
                    ),
                    required_features: wgpu::Features::empty(),
                    required_limits: required_limits.clone(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                    trace: wgpu::Trace::Off,
                    experimental_features: wgpu::ExperimentalFeatures::disabled(
                    ),
                })
                .await;

            match result {
                Ok((device, queue)) => {
                    // [auto-ui patch] PLAN-098 T-03: uncaptured wgpu 错误
                    // 非 panic 化（良性降级，与 iced_widget 补丁同哲学）。
                    // 上游默认 handler 直接 panic——DEBT-008「进程静默退出」
                    // 形态②实录：`iced_wgpu.offscreen.source_texture`
                    // invalid → Texture::create_view 校验错误 → 主线程
                    // panic（iced 0.14 + wgpu 27.0.1，panic 日志在案）。
                    // 降级语义：校验/设备错误只记日志，调用面自行降级
                    // （screenshot 返回空帧等）；进程存活，MCP 面继续服务。
                    device.on_uncaptured_error(std::sync::Arc::new(|error| {
                        log::error!(
                            "[WGPU-DEGRADE] uncaptured wgpu error (degraded, no panic): {error}"
                        );
                        eprintln!(
                            "[WGPU-DEGRADE] uncaptured wgpu error (degraded, no panic): {error}"
                        );
                    }));
                    #[cfg(target_os = "linux")]
                    if crate::desktop::active() {
                        // wgpu-core reports device loss via this callback, outside
                        // error scopes, including loss during surface configuration.
                        let failed = desktop_output::failure_flag();
                        device.set_device_lost_callback(move |reason, message| {
                            if reason == wgpu::DeviceLostReason::Unknown {
                                eprintln!("[desktop-rq] output device lost: {message}");
                                failed.store(true, std::sync::atomic::Ordering::Release);
                            }
                        });
                    }
                    if std::env::var_os("AUTO_OS_RQ_TRACE").is_some() {
                        eprintln!("[desktop-rq] device ready pid={} max_texture_2d={} profile_index={} adapter={:?}",
                            std::process::id(), device.limits().max_texture_dimension_2d,
                            index, adapter.get_info());
                    }
                    let engine = Engine::new(
                        &adapter,
                        device,
                        queue,
                        format,
                        settings.antialiasing,
                        shell,
                    );

                    return Ok(Compositor {
                        instance,
                        adapter,
                        format,
                        alpha_mode,
                        engine,
                        settings,
                    });
                }
                Err(error) => {
                    errors.push((required_limits, error));
                }
            }
        }

        Err(Error::RequestDeviceFailed(errors))
    }

    fn surface_config(&self, width: u32, height: u32) -> wgpu::SurfaceConfiguration {
        wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.format,
            present_mode: self.settings.present_mode,
            width,
            height,
            alpha_mode: self.alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        }
    }

    #[cfg(target_os = "linux")]
    fn configure_desktop(
        &self,
        surface: &wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<(), desktop_output::Failure> {
        use desktop_output::Failure;
        use futures::FutureExt;
        use wgpu::wgc::present::ConfigureSurfaceError;

        // wgpu 27's Surface::configure returns () even after validation fails.
        // Its API-side configuration cache cannot prove the swapchain exists.
        let device = &self.engine.device;
        let filters = [
            wgpu::ErrorFilter::Validation,
            wgpu::ErrorFilter::Internal,
            wgpu::ErrorFilter::OutOfMemory,
        ];
        for filter in filters {
            device.push_error_scope(filter);
        }
        surface.configure(device, &self.surface_config(width, height));

        // Native wgpu-core resolves pops synchronously. Pop all three even on
        // failure and never block the event loop waiting for a future backend.
        for result in filters.map(|_| device.pop_error_scope().now_or_never()) {
            let Some(error) = result.ok_or_else(|| {
                Failure::Fatal("Surface::configure error scope still pending".into())
            })? else {
                continue;
            };
            if let wgpu::Error::Validation { source, .. } = &error
                && let Some(ConfigureSurfaceError::InvalidSurface) = source
                    .source()
                    .and_then(|cause| cause.downcast_ref::<ConfigureSurfaceError>())
            {
                return Err(Failure::InvalidSurface(error.to_string()));
            }
            return Err(Failure::Fatal(error.to_string()));
        }
        Ok(())
    }
}

/// Creates a [`Compositor`] with the given [`Settings`] and window.
pub async fn new<W: compositor::Window>(
    settings: Settings,
    compatible_window: W,
    shell: Shell,
) -> Result<Compositor, Error> {
    Compositor::request(settings, Some(compatible_window), shell).await
}

// A desktop timer advances the broker even when no visible pixels change.
// Coalesce requests until the next present. A redraw from the OS without
// a desktop hint always presents, as do unrelated iced applications.
thread_local! {
    static DESKTOP_REDRAW: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

pub fn desktop_redraw(changed: bool) {
    crate::desktop::activate();
    DESKTOP_REDRAW.with(|hint| hint.set(Some(hint.get().unwrap_or(false) || changed)));
}

pub fn desktop_end() {
    DESKTOP_REDRAW.set(None);
    #[cfg(target_os = "linux")]
    desktop_output::end_session();
    crate::desktop::end_session();
}

/// A failed output requires the desktop host to close its children and exit.
#[cfg(target_os = "linux")]
pub fn desktop_output_failed() -> bool {
    desktop_output::failed()
}

fn take_redraw() -> bool {
    DESKTOP_REDRAW.with(|hint| hint.take().unwrap_or(true)) || crate::desktop::needs_retirement()
}

/// Presents the given primitives with the given [`Compositor`].
pub fn present(
    renderer: &mut Renderer,
    surface: &mut wgpu::Surface<'static>,
    viewport: &Viewport,
    background_color: Color,
    on_pre_present: impl FnOnce(),
) -> Result<(), compositor::SurfaceError> {
    #[cfg(feature = "image")]
    let pending = crate::desktop::active() && renderer.image_cache.borrow().has_pending();
    #[cfg(not(feature = "image"))]
    let pending = false;
    if !take_redraw() && !pending {
        crate::desktop::poll(renderer);
        return Ok(());
    }
    match surface.get_current_texture() {
        Ok(frame) => {
            let view = &frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());

            let _submission = renderer.present(
                Some(background_color),
                frame.texture.format(),
                view,
                viewport,
            );

            // Present the frame
            on_pre_present();
            frame.present();
            crate::desktop::finish_frame(renderer);
            static METRICS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if *METRICS.get_or_init(|| std::env::var_os("AUTO_OS_RQ_METRICS").is_some()) {
                static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                let pid = std::process::id();
                eprintln!("[rq-present] pid={pid} seq={seq}");
                renderer.engine.queue.on_submitted_work_done(move || {
                    eprintln!("[rq-complete] pid={pid} seq={seq}");
                });
                crate::desktop::submitted(renderer, seq);
            }
            static FIRST_PRESENT: std::sync::Once = std::sync::Once::new();
            FIRST_PRESENT.call_once(|| {
                if std::env::var_os("AUTO_OS_RQ_TRACE").is_some() {
                    eprintln!("[desktop-rq] first wgpu present pid={}", std::process::id());
                }
            });

            Ok(())
        }
        Err(error) => match error {
            wgpu::SurfaceError::Timeout => {
                Err(compositor::SurfaceError::Timeout)
            }
            wgpu::SurfaceError::Outdated => {
                Err(compositor::SurfaceError::Outdated)
            }
            wgpu::SurfaceError::Lost => Err(compositor::SurfaceError::Lost),
            wgpu::SurfaceError::OutOfMemory => {
                Err(compositor::SurfaceError::OutOfMemory)
            }
            wgpu::SurfaceError::Other => Err(compositor::SurfaceError::Other),
        },
    }
}

impl graphics::Compositor for Compositor {
    type Renderer = Renderer;
    #[cfg(target_os = "linux")]
    type Surface = desktop_output::Output<wgpu::Surface<'static>>;
    #[cfg(not(target_os = "linux"))]
    type Surface = wgpu::Surface<'static>;

    async fn with_backend(
        settings: graphics::Settings,
        _display: impl compositor::Display,
        compatible_window: impl compositor::Window,
        shell: Shell,
        backend: Option<&str>,
    ) -> Result<Self, graphics::Error> {
        match backend {
            None | Some("wgpu") => {
                let mut settings = Settings::from(settings);

                if let Some(backends) = wgpu::Backends::from_env() {
                    settings.backends = backends;
                }

                if let Some(present_mode) = settings::present_mode_from_env() {
                    settings.present_mode = present_mode;
                }

                Ok(new(settings, compatible_window, shell).await?)
            }
            Some(backend) => Err(graphics::Error::GraphicsAdapterNotFound {
                backend: "wgpu",
                reason: error::Reason::DidNotMatch {
                    preferred_backend: backend.to_owned(),
                },
            }),
        }
    }

    fn create_renderer(&self) -> Self::Renderer {
        if std::env::var_os("AUTO_OS_RQ_TRACE").is_some() {
            eprintln!("[desktop-rq] output renderer pid={}", std::process::id());
        }
        Renderer::new(
            self.engine.clone(),
            self.settings.default_font,
            self.settings.default_text_size,
        )
    }

    fn create_surface<W: compositor::Window + Clone>(
        &mut self,
        window: W,
        width: u32,
        height: u32,
    ) -> Self::Surface {
        if std::env::var_os("AUTO_OS_RQ_TRACE").is_some() {
            eprintln!("[desktop-rq] creating output {width}x{height}");
        }
        #[cfg(target_os = "linux")]
        if crate::desktop::active() {
            DESKTOP_REDRAW.set(None);
            return desktop_output::Output::create(
                (width, height),
                || self.instance.create_surface(window.clone()).map_err(|e| e.to_string()),
                |raw| self.configure_desktop(raw, width, height),
            );
        }

        let surface = self
            .instance
            .create_surface(window)
            .expect("Create surface");
        #[cfg(target_os = "linux")]
        let surface = desktop_output::Output::Ready(surface);
        let mut surface = surface;

        if width > 0 && height > 0 {
            self.configure_surface(&mut surface, width, height);
        }

        surface
    }

    fn configure_surface(
        &mut self,
        surface: &mut Self::Surface,
        width: u32,
        height: u32,
    ) {
        DESKTOP_REDRAW.with(|hint| hint.set(None));
        #[cfg(target_os = "linux")]
        if crate::desktop::active() {
            surface.resize((width, height), |raw| self.configure_desktop(raw, width, height));
            return;
        }
        #[cfg(target_os = "linux")]
        let Some(surface) = surface.ready() else {
            return;
        };
        surface.configure(&self.engine.device, &self.surface_config(width, height));
    }

    fn information(&self) -> compositor::Information {
        let information = self.adapter.get_info();

        compositor::Information {
            adapter: information.name,
            backend: format!("{:?}", information.backend),
        }
    }

    fn present(
        &mut self,
        renderer: &mut Self::Renderer,
        surface: &mut Self::Surface,
        viewport: &Viewport,
        background_color: Color,
        on_pre_present: impl FnOnce(),
    ) -> Result<(), compositor::SurfaceError> {
        #[cfg(target_os = "linux")]
        let Some(surface) = surface.ready() else {
            // Returning Lost, Outdated or Other makes iced_winit request another
            // redraw indefinitely. Wait for resize or the host's shutdown task.
            return Ok(());
        };
        present(
            renderer,
            surface,
            viewport,
            background_color,
            on_pre_present,
        )
    }

    fn screenshot(
        &mut self,
        renderer: &mut Self::Renderer,
        viewport: &Viewport,
        background_color: Color,
    ) -> Vec<u8> {
        renderer.screenshot(viewport, background_color)
    }
}
