use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct TrayMenuIds {
    pub capture: MenuId,
    pub settings: MenuId,
    pub about: MenuId,
    pub quit: MenuId,
}

/// Genera un ícono RGBA de 32×32 (mira de captura sobre fondo redondeado)
fn create_default_icon() -> Result<Icon, Box<dyn std::error::Error>> {
    const SIZE: u32 = 32;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = (x as i32 - 15).abs().max(0) as u32;
            let dy = (y as i32 - 15).abs().max(0) as u32;
            let outside_corner = dx > 11 && dy > 11 && (dx - 11).pow(2) + (dy - 11).pow(2) > 16;

            if outside_corner {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }

            let is_border = (x == 6 || x == 25) && (6..=11).contains(&y)
                || (x == 6 || x == 25) && (20..=25).contains(&y)
                || (y == 6 || y == 25) && (6..=11).contains(&x)
                || (y == 6 || y == 25) && (20..=25).contains(&x)
                || (x == 7 || x == 24) && (7..=11).contains(&y)
                || (x == 7 || x == 24) && (20..=24).contains(&y)
                || (y == 7 || y == 24) && (7..=11).contains(&x)
                || (y == 7 || y == 24) && (20..=24).contains(&x);

            let is_center = (13..=18).contains(&x) && (13..=18).contains(&y)
                && ((x as i32 - 15).abs() + (y as i32 - 15).abs() <= 4);

            if is_border || is_center {
                rgba.extend_from_slice(&[255, 255, 255, 255]);
            } else {
                rgba.extend_from_slice(&[99, 102, 241, 255]); // Indigo-500
            }
        }
    }

    Ok(Icon::from_rgba(rgba, SIZE, SIZE)?)
}

pub fn build_tray(
    tooltip: &str,
    english: bool,
) -> Result<(TrayIcon, TrayMenuIds), Box<dyn std::error::Error>> {
    let capture_item = MenuItem::new(
        if english {
            "Take a screenshot"
        } else {
            "Tome una captura de pantalla"
        },
        true,
        None,
    );
    let settings_item = MenuItem::new(
        if english { "Options..." } else { "Opciones..." },
        true,
        None,
    );
    let about_item = MenuItem::new(
        if english { "About..." } else { "Acerca de..." },
        true,
        None,
    );
    let quit_item = MenuItem::new(if english { "Quit" } else { "Salir" }, true, None);

    let ids = TrayMenuIds {
        capture: capture_item.id().clone(),
        settings: settings_item.id().clone(),
        about: about_item.id().clone(),
        quit: quit_item.id().clone(),
    };

    let menu = Menu::new();
    menu.append(&capture_item)?;
    menu.append(&settings_item)?;
    menu.append(&about_item)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&quit_item)?;

    let tray_icon = TrayIconBuilder::new()
        .with_tooltip(tooltip)
        .with_icon(create_default_icon()?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?;

    Ok((tray_icon, ids))
}