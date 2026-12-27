#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    use buttonscli::startup::StartupRequest;
    // `buttonscli ctl <command>` / `buttonscli mcp`: the agent control helper,
    // for installs that ship only this file. On Windows prefer
    // `buttonsclictl.exe`: this GUI build prints only into pipes, not consoles.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("ctl") => std::process::exit(buttonscli::ctl::main(&args[1..])),
        Some("mcp") => std::process::exit(buttonscli::ctl::main(&args)),
        _ => {}
    }
    let startup = match StartupRequest::parse(std::env::args().skip(1)) {
        Ok(StartupRequest::Launch(options)) => options,
        Ok(StartupRequest::Help) => {
            println!("{}", buttonscli::startup::HELP);
            return Ok(());
        }
        Ok(StartupRequest::Version) => {
            println!("ButtonsCLI {}", buttonscli::BUILD_VERSION);
            return Ok(());
        }
        Err(error) => {
            eprintln!("{error}\n\n{}", buttonscli::startup::HELP);
            std::process::exit(2);
        }
    };
    // Log file and crash reports in ~/.buttonscli-native/logs (local only).
    buttonscli::diagnostics::init();

    let run = |backends, startup| {
        let options = native_options(backends);
        eframe::run_native(
            "ButtonsCLI",
            options,
            Box::new(move |cc| {
                Ok(Box::new(buttonscli::app::ButtonsApp::new_with_startup(
                    cc, startup,
                )))
            }),
        )
    };
    #[cfg(target_os = "linux")]
    if let Some(backends) = vulkan_is_enough() {
        match run(Some(backends), startup.clone()) {
            // The window could not use Vulkan after all: OpenGL still might.
            Err(eframe::Error::Wgpu(error)) => {
                log::warn!("Vulkan could not draw the window ({error}); trying every driver");
            }
            result => return result,
        }
    }
    // Vulkan comes with the graphics card's driver. Virtual machines, remote
    // desktops and PCs without that driver have only DirectX 12, which every
    // Windows 10 and 11 can also draw on the CPU.
    #[cfg(windows)]
    if eframe::wgpu::Backends::from_env().is_none() {
        use eframe::wgpu::Backends;
        match run(Some(Backends::VULKAN | Backends::GL), startup.clone()) {
            Err(eframe::Error::Wgpu(error)) => {
                log::warn!("Vulkan could not draw the window ({error}); trying DirectX 12");
                return run(Some(Backends::DX12), startup);
            }
            result => return result,
        }
    }
    run(None, startup)
}

#[cfg(not(target_arch = "wasm32"))]
fn native_options(backends: Option<eframe::wgpu::Backends>) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ButtonsCLI")
            .with_icon(buttonscli::app_icon())
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([760.0, 480.0]),
        wgpu_options: low_memory_wgpu(backends),
        ..Default::default()
    }
}

/// egui starts OpenGL beside Vulkan and then uses one of them; the idle
/// OpenGL driver costs about 25 MB and several threads. Skip it when Vulkan
/// has a real GPU, or when there is no GPU at all (both would draw on the
/// CPU). With a GPU that only OpenGL can use, keep both.
#[cfg(target_os = "linux")]
fn vulkan_is_enough() -> Option<eframe::wgpu::Backends> {
    use eframe::wgpu;
    if wgpu::Backends::from_env().is_some() {
        return None; // WGPU_BACKEND decides.
    }
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let adapters = instance.enumerate_adapters(wgpu::Backends::VULKAN);
    let hardware = adapters
        .iter()
        .any(|adapter| adapter.get_info().device_type != wgpu::DeviceType::Cpu);
    let gpu_present = std::fs::read_dir("/dev/dri").is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with("render"))
    });
    (!adapters.is_empty() && (hardware || !gpu_present)).then_some(wgpu::Backends::VULKAN)
}

/// A terminal draws little: prefer the power-saving GPU and small GPU memory
/// blocks over egui's high-performance defaults. `WGPU_POWER_PREF` still wins.
#[cfg(not(target_arch = "wasm32"))]
fn low_memory_wgpu(
    backends: Option<eframe::wgpu::Backends>,
) -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
    use eframe::wgpu;
    let defaults = WgpuSetupCreateNew::default();
    let base = defaults.device_descriptor.clone();
    let mut instance_descriptor = defaults.instance_descriptor.clone();
    if let Some(backends) = backends {
        instance_descriptor.backends = backends;
    }
    let setup = WgpuSetupCreateNew {
        instance_descriptor,
        power_preference: wgpu::PowerPreference::from_env()
            .unwrap_or(wgpu::PowerPreference::LowPower),
        device_descriptor: std::sync::Arc::new(move |adapter| wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..base(adapter)
        }),
        ..defaults
    };
    eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}
