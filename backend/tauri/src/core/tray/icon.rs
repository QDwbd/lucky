use dashmap::DashMap;
use once_cell::sync::Lazy;
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub enum TrayIcon {
    #[default]
    Normal,
    Tun,
    SystemProxy,
}

impl From<TrayIcon> for &'static str {
    fn from(icon: TrayIcon) -> Self {
        match icon {
            TrayIcon::Normal => "normal",
            TrayIcon::Tun => "tun",
            TrayIcon::SystemProxy => "system_proxy",
        }
    }
}

impl From<&TrayIcon> for &'static str {
    fn from(icon: &TrayIcon) -> Self {
        match icon {
            TrayIcon::Normal => "normal",
            TrayIcon::Tun => "tun",
            TrayIcon::SystemProxy => "system_proxy",
        }
    }
}

static RAW_ICON: Lazy<Arc<DashMap<&'static str, Vec<u8>>>> = Lazy::new(|| {
    let m = DashMap::new();
    {
        m.insert(
            TrayIcon::Tun.into(),
            include_bytes!("../../../icons/win-tray-icon-blue.png").to_vec(),
        );
        m.insert(
            TrayIcon::SystemProxy.into(),
            include_bytes!("../../../icons/win-tray-icon-pink.png").to_vec(),
        );
        m.insert(
            TrayIcon::Normal.into(),
            include_bytes!("../../../icons/win-tray-icon.png").to_vec(),
        );
    }
    Arc::new(m)
});

static RESIZED_ICON_CACHE: Lazy<Arc<DashMap<&'static str, Vec<u8>>>> = Lazy::new(|| {
    let m = DashMap::new();
    {
        let scale_factor = crate::utils::help::get_max_scale_factor();
        resize_images(&m, scale_factor);
    }
    Arc::new(m)
});

fn resize_images(map: &DashMap<&'static str, Vec<u8>>, scale_factor: f64) {
    for item in RAW_ICON.iter() {
        let (mode, icon) = item.pair();
        // 缩放失败就用原图，别崩
        let icon = crate::utils::help::resize_tray_image(icon, scale_factor)
            .unwrap_or_else(|_| icon.clone());
        map.insert(*mode, icon);
    }
}

pub fn on_scale_factor_changed(scale_factor: f64) {
    resize_images(&RESIZED_ICON_CACHE, scale_factor);
}

pub fn get_icon(mode: &TrayIcon) -> Vec<u8> {
    RESIZED_ICON_CACHE
        .get::<&'static str>(&Into::<&'static str>::into(mode))
        .map(|icon| icon.clone())
        .unwrap_or_default()
}
