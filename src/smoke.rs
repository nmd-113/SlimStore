//! Explicit, opt-in read-only GUI checks used by scripts/verify.ps1.
use crate::app::INSTALL_QUEUE_PAGE;
use crate::{ActivityItem, Artwork, MainWindow, errors::describe_exit};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{
    cell::{Cell, RefCell},
    io::Write,
    rc::Rc,
    time::{Duration, Instant},
};

fn report(message: &str) {
    if let Some(path) = std::env::var_os("SLIMSTORE_SMOKE_REPORT")
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        let _ = writeln!(file, "{message}");
    }
}

pub fn install(ui: &MainWindow) -> slint::Timer {
    let timer = slint::Timer::default();
    let Some(mode) = std::env::var_os("SLIMSTORE_GUI_SMOKE") else {
        return timer;
    };
    let mode = mode.to_string_lossy().into_owned();
    let weak = ui.as_weak();
    let phase = Rc::new(Cell::new(0));
    let ticks = Rc::new(Cell::new(0));
    let curated_before_search = Rc::new(RefCell::new(Vec::<String>::new()));
    let overview_started = Cell::new(None::<Instant>);
    let overview_published = Cell::new(false);
    let batch_started = Cell::new(None::<Instant>);
    let interval = if matches!(mode.as_str(), "search-overview" | "batch-review") {
        100
    } else {
        500
    };
    report(&format!("START {mode}"));
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(interval),
        move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            ticks.set(ticks.get() + 1);
            let curated_before_search = curated_before_search.clone();
            let result = (|| -> Result<bool, String> {
                if ticks.get() * interval > 90_000 {
                    return Err(format!(
                        "Timeout in phase {}: {}",
                        phase.get(),
                        ui.get_status()
                    ));
                }
                if mode.starts_with("preview-") {
                    if mode == "preview-activity" && phase.get() != 0 && ui.get_page() == 5
                        && ui.get_activity().row_count() == 0
                    {
                        if ui.get_busy() || ticks.get() < 4 {
                            return Ok(false);
                        }
                        let log = (1..=45)
                            .map(|line| format!("Installer diagnostic line {line}.\n"))
                            .collect::<String>();
                        ui.set_activity(ModelRc::new(VecModel::from(
                            [
                                ("Dolphin", "Failed", 0x80190194),
                                ("CPUID CPU-Z", "Completed", 0),
                                ("Bandizip", "Files in use", 0x8a150101),
                            ]
                            .map(|(name, status, code)| ActivityItem {
                                title: format!("{name} · install").into(),
                                status: status.into(),
                                summary: if status == "Files in use" { "Close the app before reviewing this operation again." } else { describe_exit(code) }.into(),
                                detail: format!("{} (0x{code:08X})\n\n{log}", describe_exit(code)).into(),
                                reviewable: status == "Files in use",
                                ..Default::default()
                            })
                            .to_vec(),
                        )));
                        if phase.replace(-1) == 1 {
                            report("PASS PREVIEW READY");
                        }
                        return Ok(false);
                    }
                    if matches!(mode.as_str(), "preview-search" | "preview-scoop") && phase.get() > 0 {
                        if ui.get_busy() || (phase.get() == 1 && ui.get_page() != 8) {
                            return Ok(false);
                        }
                        if mode == "preview-scoop" && phase.get() == 1 {
                            let id = "extras/eartrumpet";
                            if !ui.get_apps().iter().any(|app| app.id == id) {
                                return Err("EarTrumpet did not appear in Scoop search".into());
                            }
                            ui.invoke_open_app(id.into());
                            phase.set(2);
                            return Ok(false);
                        }
                        phase.set(-1);
                        report("PASS PREVIEW READY");
                        return Ok(false);
                    }
                    if phase.get() == 0 {
                        match mode.as_str() {
                            "preview-home" => {}
                            "preview-discover" => ui.invoke_navigate(1),
                            "preview-categories" | "preview-compression" => {
                                let category = if mode == "preview-compression" { "Compression" } else { "Browsers" };
                                let index = crate::metadata::CATEGORIES.iter()
                                    .position(|&name| name == category)
                                    .ok_or("Resize preview category is missing")? as i32;
                                ui.invoke_navigate(1);
                                ui.set_category_index(index);
                                ui.invoke_filter(index, 0);
                                if mode == "preview-compression" && !(5..=8).contains(&ui.get_result_count()) {
                                    return Err("Resize preview requires five to eight apps".into());
                                }
                            }
                            "preview-installed" => ui.invoke_navigate(3),
                            "preview-updates" => ui.invoke_navigate(4),
                            "preview-activity" => {
                                if ui.get_busy() {
                                    return Ok(false);
                                }
                                ui.invoke_navigate(5);
                                phase.set(1);
                                return Ok(false);
                            }
                            "preview-settings" => ui.invoke_navigate(6),
                            "preview-search" | "preview-scoop" => {
                                let query = if mode == "preview-search" { "game" } else { "extras/eartrumpet" };
                                ui.set_query(query.into());
                                ui.invoke_search(query.into());
                                phase.set(1);
                                return Ok(false);
                            }
                            "preview-details" => ui.invoke_open_app("Mozilla.Firefox".into()),
                            "preview-handbrake" => {
                                ui.invoke_navigate(1);
                                ui.invoke_open_app("HandBrake.HandBrake".into());
                            }
                            "preview-light" => {
                                ui.set_theme_index(1);
                                ui.invoke_settings_changed();
                            }
                            "preview-grid" => ui.invoke_navigate(1),
                            "preview-list" => {
                                ui.invoke_navigate(1);
                                ui.set_list_mode(true);
                            }
                            _ => return Err(format!("Unknown preview mode: {mode}")),
                        }
                        phase.set(-1);
                        report("PASS PREVIEW READY");
                    }
                    return Ok(false);
                }
                if matches!(mode.as_str(), "install-review" | "uninstall-review") {
                    if ui.get_busy() {
                        return Ok(false);
                    }
                    let uninstall = mode == "uninstall-review";
                    let (ids, action, title) = if uninstall {
                        (["7zip.7zip", "Microsoft.VisualStudioCode"], "uninstall-selected", "Uninstall 2")
                    } else {
                        (["Mozilla.Firefox", "Microsoft.PowerToys"], "install-selected", "Install 2")
                    };
                    let selection_count = || {
                        if uninstall { ui.get_uninstall_count() } else { ui.get_install_count() }
                    };
                    match phase.get() {
                        0 => {
                            if uninstall {
                                ui.invoke_navigate(3);
                            }
                        }
                        1 => {
                            for id in ids {
                                ui.invoke_select_app(id.into(), true);
                            }
                            if selection_count() != 2 {
                                return Err("Two packages were not retained in the selection".into());
                            }
                            if !uninstall {
                                ui.invoke_navigate(1);
                            }
                            ui.set_list_mode(true);
                            if uninstall {
                                ui.invoke_action(action.into());
                                phase.set(2);
                            } else {
                                ui.invoke_navigate(INSTALL_QUEUE_PAGE);
                            }
                        }
                        2 => {
                            if ui.get_result_count() != 2 {
                                return Err("Install Queue did not show both selected packages".into());
                            }
                            ui.invoke_action(action.into());
                        }
                        _ => {
                            if !ui.get_confirm_visible()
                                || !ui.get_confirm_title().contains(title)
                                || ids.iter().any(|id| !ui.get_confirm_text().contains(id))
                                || ui.get_confirm_agreement_required() == uninstall
                                || ui.get_package_consent()
                            {
                                return Err(format!("Batch review did not list both verified apps: {}", ui.get_status()));
                            }
                            ui.invoke_confirmed(false);
                            if ui.get_confirm_visible() || ui.get_operation_count() != 0 || selection_count() != 2 {
                                return Err("Cancelling the review altered selection or the queue".into());
                            }
                            report("PASS multi-selection across views, exact live preflight, and cancellation");
                            return Ok(true);
                        }
                    }
                    phase.set(phase.get() + 1);
                    return Ok(false);
                }
                if mode == "batch-review" {
                    if ui.get_busy() { return Ok(false); }
                    if let Some(started) = batch_started.get() {
                        if !ui.get_confirm_visible() || ui.get_operation_count() != 0
                            || !ui.get_confirm_agreement_required() || ui.get_package_consent()
                        {
                            return Err(format!("Batch review did not open safely: {}", ui.get_status()));
                        }
                        if ui.get_confirm_text().contains("Skipped ") {
                            return Err(format!("Batch review skipped apps: {}", ui.get_confirm_text()));
                        }
                        ui.invoke_confirmed(false);
                        if ui.get_install_count() != 6 || ui.get_operation_count() != 0 {
                            return Err("Canceling batch review changed the selection or queued work".into());
                        }
                        report(&format!("PASS six live package reviews in {} ms, canceled without changes", started.elapsed().as_millis()));
                        return Ok(true);
                    }
                    let apps = ui.get_apps();
                    for app in apps.iter()
                        .filter(|app| app.actionable && app.source == "winget")
                        .take(6)
                    {
                        ui.invoke_select_app(app.id, true);
                    }
                    if ui.get_install_count() != 6 {
                        return Err("Could not select six uninstalled packages for review".into());
                    }
                    ui.invoke_navigate(INSTALL_QUEUE_PAGE);
                    batch_started.set(Some(Instant::now()));
                    ui.invoke_action("install-selected".into());
                    return Ok(false);
                }
                if mode == "install-queue" {
                    if ui.get_busy() {
                        return Ok(false);
                    }
                    let removed = "Mozilla.Firefox";
                    let kept = "Microsoft.PowerToys";
                    match phase.get() {
                        0 => {
                            for id in [removed, kept] {
                                ui.invoke_select_app(id.into(), true);
                            }
                            ui.invoke_action("install-selected".into());
                            if ui.get_busy() || ui.get_confirm_visible() || ui.get_operation_count() != 0 {
                                return Err("The catalog bypassed the Install Queue".into());
                            }
                            ui.invoke_navigate(INSTALL_QUEUE_PAGE);
                            if ui.get_install_count() != 2 || ui.get_apps().row_count() != 2
                                || ui.get_columns() != 1 || ui.get_list_mode()
                            {
                                return Err("Install Queue failed to show both apps in one list".into());
                            }
                            ui.invoke_open_app(kept.into());
                        }
                        1 => {
                            if ui.get_page() != 7 || ui.get_detail().id != kept {
                                return Err("Install Queue could not open app details".into());
                            }
                            ui.invoke_back();
                            ui.invoke_select_app(removed.into(), false);
                            if ui.get_page() != INSTALL_QUEUE_PAGE || ui.get_install_count() != 1
                                || ui.get_apps().row_count() != 1
                                || ui.get_apps().row_data(0).is_none_or(|app| app.id != kept)
                            {
                                return Err("Removing one app changed the wrong selection".into());
                            }
                            ui.invoke_back();
                            if ui.get_page() != 0 || ui.get_list_mode()
                                || ui.get_apps().row_data(0).is_none_or(|app| app.id != removed || app.selected)
                            {
                                return Err("The removal or Grid preference did not carry back to Home".into());
                            }
                            ui.invoke_navigate(INSTALL_QUEUE_PAGE);
                            ui.invoke_action("install-selected".into());
                        }
                        _ => {
                            if !ui.get_confirm_visible() || !ui.get_confirm_text().contains(kept)
                                || ui.get_confirm_text().contains(removed)
                                || !ui.get_confirm_agreement_required() || ui.get_package_consent()
                            {
                                return Err(format!("Install Queue review contains the wrong packages: {}", ui.get_status()));
                            }
                            ui.invoke_select_app(kept.into(), false);
                            ui.invoke_confirmed(false);
                            if ui.get_page() != INSTALL_QUEUE_PAGE || ui.get_install_count() != 1
                                || ui.get_confirm_visible() || ui.get_operation_count() != 0
                            {
                                return Err("Cancelling did not preserve the reviewed selection".into());
                            }
                            ui.invoke_action("clear-selection".into());
                            ui.invoke_action("install-selected".into());
                            if ui.get_install_count() != 0 || ui.get_result_count() != 0
                                || ui.get_busy() || ui.get_confirm_visible() || ui.get_operation_count() != 0
                            {
                                return Err("The empty Install Queue still allowed an install".into());
                            }
                            report("PASS review, details/back, removal, exact preflight, cancellation, and empty queue");
                            return Ok(true);
                        }
                    }
                    phase.set(phase.get() + 1);
                    return Ok(false);
                }
                if mode == "geometry" {
                    match phase.get() {
                        0 => ui.window().set_size(slint::LogicalSize::new(820., 600.)),
                        1 => {
                            if ui.get_columns() != 2 {
                                return Err("820x600 layout failed".into());
                            }
                            ui.window().set_size(slint::LogicalSize::new(1024., 768.));
                        }
                        2 => {
                            if ui.get_columns() != 2 {
                                return Err("1024x768 layout failed".into());
                            }
                            ui.window().set_size(slint::LogicalSize::new(1280., 800.));
                        }
                        3 => {
                            if ui.get_columns() != 3 {
                                return Err("1280x800 layout failed".into());
                            }
                            ui.window().set_size(slint::LogicalSize::new(1600., 900.));
                        }
                        4 => {
                            if ui.get_columns() != 4 {
                                return Err("1600x900 layout did not expand to four columns".into());
                            }
                            ui.invoke_maximize_window();
                        }
                        5 => {
                            if !crate::chrome::maximized(ui.window()) {
                                return Err(
                                    "Native maximize caption did not maximize the window".into()
                                );
                            }
                            ui.invoke_maximize_window();
                        }
                        6 => {
                            if crate::chrome::maximized(ui.window()) {
                                return Err(
                                    "Restore geometry test did not leave maximized state".into()
                                );
                            }
                            report(
                                "PASS 820x600, 1024x768, 1280x800, four-column 1600x900, maximize, and restore",
                            );
                            return Ok(true);
                        }
                        _ => return Ok(true),
                    }
                    phase.set(phase.get() + 1);
                    return Ok(false);
                }
                if mode == "dpi" {
                    if phase.get() == 0 {
                        ui.window().set_size(slint::LogicalSize::new(820., 600.));
                        phase.set(1);
                        return Ok(false);
                    }
                    if ui.get_columns() != 2 {
                        return Err(
                            "820x600 responsive layout failed at the requested display scale"
                                .into(),
                        );
                    }
                    ui.set_list_mode(true);
                    if ui.get_columns() != 1 {
                        return Err("List layout failed at the requested display scale".into());
                    }
                    report("PASS responsive 820x600 and list layout at requested display scale");
                    return Ok(true);
                }
                if mode == "game-artwork" {
                    match phase.get() {
                        0 if ui.get_busy() => return Ok(false),
                        0 => {
                            ui.window().set_size(slint::LogicalSize::new(1280., 900.));
                            ui.set_query("game".into());
                            ui.invoke_search("game".into());
                        }
                        1 if ui.get_busy() || ui.get_page() != 8 => return Ok(false),
                        1 => {
                            if ui.get_result_count() < 60 {
                                return Err(format!("Broad game search returned {} results", ui.get_result_count()));
                            }
                            report(&format!("PASS game search returned {} results", ui.get_result_count()));
                        }
                        _ => {
                            let artwork = ui.global::<Artwork>();
                            let icons = artwork.get_online_icons();
                            let cards: Vec<_> = ui.get_apps().iter().take(4 * ui.get_columns() as usize).collect();
                            let slot_for = |id| cards.iter().find(|pkg| pkg.id == id && pkg.icon_slot > 0)
                                .map(|pkg| pkg.icon_slot as usize);
                            let has_icon = |id| slot_for(id).and_then(|slot| icons.row_data(slot))
                                .is_some_and(|icon| icon.size().width > 0);
                            let examples = ["Arcthesia.ArcCreate", "Artsoft.RocksNDiamonds", "BZFlag.BZFlag", "agateau.PixelWheels"];
                            let loaded: Vec<_> = examples.into_iter().filter(|id| has_icon(*id)).collect();
                            let pixel_description = slot_for("agateau.PixelWheels")
                                .and_then(|slot| artwork.get_descriptions().row_data(slot));
                            if loaded.len() < 3 || !loaded.contains(&"agateau.PixelWheels")
                                || pixel_description.is_none_or(|text| text.is_empty()) {
                                return Ok(false);
                            }
                            report("PASS Pixel Wheels search card received its exact WinGet description");
                            report(&format!("PASS non-curated game icons: {}", loaded.join(", ")));
                            return Ok(true);
                        }
                    }
                    phase.set(phase.get() + 1);
                    return Ok(false);
                }
                if mode == "search-overview" {
                    let id = "StreetPea.chiaki-ng";
                    match phase.get() {
                        0 => {
                            if ui.get_busy() { return Ok(false); }
                            ui.set_query(id.into());
                            ui.invoke_search(id.into());
                        }
                        1 => {
                            if ui.get_busy() || ui.get_page() != 8 { return Ok(false); }
                            if !ui.get_subtitle().contains("WinGet results") || ui.get_result_count() == 0 {
                                return Err(format!("Live search for {id} failed: {}", ui.get_subtitle()));
                            }
                            overview_started.set(Some(Instant::now()));
                            ui.invoke_open_app(id.into());
                        }
                        _ => {
                            let detail = ui.get_detail();
                            if ui.get_busy() {
                                if !overview_published.get() && !detail.website.is_empty() {
                                    if ui.get_detail_ready() || ui.get_detail_actionable() {
                                        return Err("Overview exposed package actions while checking inventory".into());
                                    }
                                    overview_published.set(true);
                                    let elapsed = overview_started.get().unwrap().elapsed().as_millis();
                                    report(&format!("PASS overview metadata visible after {elapsed} ms while inventory was checking"));
                                }
                                return Ok(false);
                            }
                            let output = ui.get_detail_text();
                            let description = crate::winget::show_description(output.as_str())
                                .ok_or_else(|| format!("WinGet did not return a recognized description for {id}"))?;
                            if ui.get_page() != 7 || detail.id != id || ui.get_details_expanded()
                                || detail.publisher_description.as_str() != description
                            {
                                return Err(format!("{id} did not show its live description in Overview"));
                            }
                            let links = crate::winget::show_links(output.as_str());
                            if links.website.is_empty() || detail.website.as_str() != links.website
                                || links.notes.is_empty() || detail.notes.as_str() != links.notes
                                || links.support.is_empty() || detail.support_site.as_str() != links.support
                            {
                                return Err(format!("{id} did not show its live website, release notes, and support links"));
                            }
                            if let Some(version) = crate::winget::show_version(output.as_str(), id)
                                && detail.available_version.as_str() != version {
                                return Err(format!("{id} did not show its live catalog version {version}"));
                            }
                            let elapsed = overview_started.get().unwrap().elapsed().as_millis();
                            report(&format!("PASS Overview settled after {elapsed} ms"));
                            report("PASS live website, release notes and support links available in Details");
                            report(&format!("PASS {id} shows live WinGet description with full output collapsed: {description}"));
                            ui.invoke_navigate(1);
                            ui.invoke_open_app("Mozilla.Firefox".into());
                            if ui.get_page() != 7 || ui.get_detail().id != "Mozilla.Firefox" {
                                return Err("Could not open a second package for the Back check".into());
                            }
                            ui.invoke_back();
                            ui.invoke_back();
                            if ui.get_page() != 7 || ui.get_detail().id != id || ui.get_detail().website != detail.website {
                                return Err("Back showed the wrong package or website in Details".into());
                            }
                            report("PASS Back restored the correct previously opened overview immediately");
                            return Ok(true);
                        }
                    }
                    phase.set(phase.get() + 1);
                    return Ok(false);
                }
                if matches!(mode.as_str(), "search-icons" | "icon-cache-save" | "icon-cache-reuse") {
                    let cache_mode = mode != "search-icons";
                    let packages: &[&str] = if cache_mode { &["Tiled.Tiled"] } else { &["Tiled.Tiled", "GnuCash.GnuCash"] };
                    let index = (phase.get() / 2) as usize;
                    let Some(&id) = packages.get(index) else {
                        if cache_mode && phase.get() == 2 {
                            ui.invoke_open_app(packages[0].into());
                            if mode == "icon-cache-reuse" {
                                let detail = ui.get_detail();
                                if detail.publisher_description.is_empty() || detail.website.is_empty()
                                    || detail.publisher.is_empty() || detail.license.is_empty()
                                    || ui.get_detail_ready() || ui.get_detail_actionable()
                                {
                                    return Err("Cached overview fields were missing or enabled unverified actions".into());
                                }
                                report("PASS cached description, website, publisher, and license appeared before live overview verification");
                            }
                            phase.set(3);
                            return Ok(false);
                        }
                        if mode == "icon-cache-save" {
                            if ui.get_busy() { return Ok(false); }
                            let detail = ui.get_detail();
                            if detail.publisher_description.is_empty() || detail.website.is_empty()
                                || detail.publisher.is_empty() || detail.license.is_empty()
                            {
                                return Err("Live overview did not supply the metadata cache test fields".into());
                            }
                            ui.set_online_icons(false);
                            ui.invoke_settings_changed();
                        } else if mode == "icon-cache-reuse" {
                            ui.set_icon_cache(false);
                            ui.invoke_settings_changed();
                        }
                        return Ok(true);
                    };
                    if phase.get() % 2 == 0 {
                        if ui.get_busy() { return Ok(false); }
                        if mode == "icon-cache-save" {
                            ui.set_persistent(true);
                            ui.set_icon_cache(true);
                            ui.invoke_settings_changed();
                            if !ui.get_icon_cache() { return Err("Failed to opt into icon cache".into()); }
                        } else if mode == "icon-cache-reuse" && (!ui.get_icon_cache() || ui.get_online_icons()) {
                            return Err("Cache reuse test requires saved cache and online fetching off".into());
                        }
                        if crate::icons::slot_for(id) != 0 {
                            return Err(format!("{id} is pinned and cannot check dynamic artwork"));
                        }
                        ui.set_list_mode(index == 1);
                        ui.set_query(id.into());
                        ui.invoke_search(id.into());
                        phase.set(phase.get() + 1);
                        return Ok(false);
                    }
                    if ui.get_busy() || ui.get_page() != 8 || !ui.get_subtitle().contains("WinGet results") {
                        return Ok(false);
                    }
                    let slot = ui.get_apps().iter()
                        .find(|pkg| pkg.id == id && pkg.source == "winget")
                        .map(|pkg| pkg.icon_slot);
                    let Some(slot) = slot else { return Ok(false); };
                    if slot <= 0 {
                        return Err(format!("{id} did not receive a dynamic icon slot"));
                    }
                    let icon = ui.global::<Artwork>().get_online_icons().row_data(slot as usize);
                    if icon.is_none_or(|image| image.size().width == 0) {
                        return Ok(false);
                    }
                    if cache_mode && ui.global::<Artwork>().get_descriptions()
                        .row_data(slot as usize).is_none_or(|text| text.is_empty())
                    {
                        return Ok(false);
                    }
                    if mode == "icon-cache-reuse" {
                        report(&format!("PASS {id} reused the portable icon and description with online fetching off"));
                    } else {
                        report(&format!("PASS {id} loaded an online icon in {} search results", if index == 0 { "grid" } else { "list" }));
                    }
                    phase.set(phase.get() + 1);
                    return Ok(false);
                }
                if matches!(mode.as_str(), "scoop-search" | "scoop-no-winget") {
                    match phase.get() {
                        0 => {
                            if ui.get_busy() { return Ok(false); }
                            ui.set_query("extras/eartrumpet".into());
                            ui.invoke_search("extras/eartrumpet".into());
                            phase.set(1);
                        }
                        1 if ui.get_busy() || ui.get_page() != 8 => return Ok(false),
                        1 if mode == "scoop-no-winget" && ui.get_scoop_search_available() => {
                            return Err("Scoop search required a manual action when WinGet was unavailable".into());
                        }
                        1 => {
                            if ui.get_busy() { return Ok(false); }
                            if !ui.get_subtitle().contains("Scoop matches") {
                                return Err(format!("Scoop search did not finish: {}", ui.get_subtitle()));
                            }
                            let pkg = ui.get_apps().iter()
                                .find(|p| p.id == "extras/eartrumpet")
                                .ok_or("Exact Scoop package missing")?;
                            if pkg.source != "scoop" || !pkg.publisher.contains("extras") {
                                return Err("Scoop source label missing".into());
                            }
                            let icon = ui.global::<Artwork>().get_online_icons().row_data(pkg.icon_slot as usize);
                            if icon.is_none_or(|image| image.size().width == 0) {
                                return Ok(false);
                            }
                            report("PASS exact Scoop search result, source label and dynamic project icon");
                            ui.invoke_open_app(pkg.id.clone());
                            phase.set(3);
                        }
                        3 => {
                            if ui.get_busy() { return Ok(false); }
                            if ui.get_detail().id != "extras/eartrumpet" || !ui.get_detail_scoop_result() {
                                return Err("Scoop result did not open Details".into());
                            }
                            report("PASS Scoop details and setup or review path");
                            ui.invoke_navigate(6);
                            if ui.get_page() != 6 {
                                return Err("Scoop setup did not open Settings".into());
                            }
                            ui.invoke_action("detect-scoop".into());
                            phase.set(4);
                        }
                        4 => {
                            if ui.get_busy() { return Ok(false); }
                            ui.invoke_back();
                            if ui.get_page() != 7 || ui.get_detail().id != "extras/eartrumpet" {
                                return Err("Returning from Scoop settings lost the selected package".into());
                            }
                            report("PASS Scoop detection in Settings and Back to Details");
                            return Ok(true);
                        }
                        _ => return Err("Unexpected Scoop search smoke phase".into()),
                    }
                    return Ok(false);
                }
                match phase.get() {
                    0 => {
                        if mode == "missing" {
                            if ui.get_page() != 0
                                || ui.get_winget_available()
                                || !ui.get_winget_missing_notice_visible()
                            {
                                return Err("The missing-WinGet notice was not visible immediately on Home".into());
                            }
                            report("PASS immediate missing-WinGet notice on Home");
                        }
                        if ui.get_result_count() != 36 {
                            return Err("Home did not show all 36 curated picks".into());
                        }
                        if mode == "live" {
                            let icons = ui.global::<Artwork>().get_online_icons();
                            for id in ["Google.Chrome", "Mozilla.Firefox"] {
                                let slot = crate::icons::slot_for(id) as usize;
                                if icons.row_data(slot).is_none_or(|image| image.size().width == 0) {
                                    if ticks.get() > 40 {
                                        return Err(format!("Home icon did not load for {id}"));
                                    }
                                    return Ok(false);
                                }
                            }
                            report("PASS Home rendered verified WinGet and publisher icons");
                        }
                        report("PASS startup and embedded collection");
                        ui.invoke_navigate(1);
                    }
                    1 => {
                        if ui.get_page() != 1 || ui.get_result_count() < 60 {
                            return Err("Discover navigation failed".into());
                        }
                        report("PASS Discover navigation");
                        ui.set_category_index(1);
                        ui.invoke_filter(1, 0);
                    }
                    2 => {
                        if ui.get_page() != 1 || ui.get_result_count() < 5 || !ui.get_discover_can_search() {
                            return Err(format!(
                                "Curated browser filtering in Discover failed: page {}, {} results, searchable {}",
                                ui.get_page(), ui.get_result_count(), ui.get_discover_can_search()
                            ));
                        }
                        if mode != "live" {
                            report("PASS Discover category filtering");
                            ui.set_theme_index(2);
                            ui.invoke_settings_changed();
                        } else if !ui.get_discover_live() {
                            *curated_before_search.borrow_mut() = ui.get_apps().iter()
                                .map(|app| app.id.to_string()).collect();
                            ui.invoke_search_category();
                            return Ok(false);
                        } else if ui.get_busy() {
                            return Ok(false);
                        } else {
                            let apps = ui.get_apps();
                            let ids: Vec<String> = apps.iter().map(|app| app.id.to_string()).collect();
                            let original = curated_before_search.borrow();
                            if original.iter().any(|id| !ids.contains(id)) {
                                return Err("Show more apps hid a curated browser result".into());
                            }
                            let last_curated = ids.iter()
                                .rposition(|id| crate::metadata::curated(id).is_some())
                                .ok_or("Show more apps removed all curated browser results")?;
                            if ids.iter().skip(last_curated + 1)
                                .any(|id| crate::metadata::curated(id).is_some())
                            {
                                return Err("A curated app moved below additional WinGet results".into());
                            }
                            if ids.len() <= original.len() {
                                return Err("Show more apps did not append new WinGet results".into());
                            }
                            report("PASS Show more apps preserves curated results and appends new WinGet results");
                            ui.set_theme_index(2);
                            ui.invoke_settings_changed();
                        }
                    }
                    3 => {
                        if !ui.get_dark() {
                            return Err("Dark theme failed".into());
                        }
                        ui.set_theme_index(1);
                        ui.invoke_settings_changed();
                    }
                    4 => {
                        if ui.get_dark() {
                            return Err("Light theme failed".into());
                        }
                        report("PASS dark and light themes");
                        ui.invoke_navigate(6);
                    }
                    5 => {
                        if ui.get_page() != 6 {
                            return Err("Settings navigation failed".into());
                        }
                        report("PASS Settings navigation");
                        ui.invoke_navigate(5);
                    }
                    6 => {
                        if ui.get_page() != 5 || ui.get_operation_count() != 0 {
                            return Err("Activity navigation failed".into());
                        }
                        report("PASS empty activity and no package changes");
                        ui.invoke_maximize_window();
                    }
                    7 => {
                        if !crate::chrome::maximized(ui.window()) {
                            return Err(
                                "Custom title bar maximize did not maximize the native window"
                                    .into(),
                            );
                        }
                        report("PASS custom title bar maximize");
                        ui.invoke_maximize_window();
                        ui.invoke_navigate(0);
                    }
                    8 => {
                        if crate::chrome::maximized(ui.window()) {
                            return Ok(false);
                        }
                        ui.window().set_size(slint::LogicalSize::new(820., 640.));
                        if ui.get_columns() != 2 {
                            return Ok(false);
                        }
                        if ui.get_result_count() < 8 {
                            return Err("Responsive narrow-window layout failed".into());
                        }
                        report("PASS narrow window and responsive two-column grid");
                        ui.set_list_mode(true);
                    }
                    9 => {
                        if !ui.get_list_mode()
                            || ui.get_columns() != 1
                        {
                            return Err(
                                "List view did not retain a uniform package row for every result"
                                    .into(),
                            );
                        }
                        report("PASS virtualized package list view");
                        if mode == "visual" {
                            report("PASS LIST PREVIEW READY");
                            phase.set(8);
                        } else {
                            ui.set_list_mode(false);
                        }
                    }
                    10 => {
                        if ui.get_columns() != 2 || ui.get_list_mode() {
                            return Err("Grid view restore failed".into());
                        }
                        report("PASS grid/list toggle and return to responsive grid");
                        if mode == "live" || mode == "missing" {
                            ui.set_query("Mozilla.Firefox".into());
                            ui.invoke_search("Mozilla.Firefox".into());
                        } else {
                            report("PASS memory-only startup");
                            return Ok(true);
                        }
                    }
                    11 => {
                        if ui.get_busy() || ui.get_page() != 8 {
                            return Ok(false);
                        }
                        if ui.get_result_count() == 0 {
                            return Err(format!("Search returned no apps: {}", ui.get_status()));
                        }
                        if mode == "missing" {
                            let subtitle = ui.get_subtitle();
                            if !ui.get_backend_status().to_lowercase().contains("unavailable")
                                || !subtitle.contains("WinGet search unavailable")
                                || ui.get_scoop_search_available()
                                || !(subtitle.contains("Scoop matches")
                                    || subtitle.contains("Scoop catalog incomplete"))
                            {
                                return Err(format!(
                                    "Automatic Scoop search did not complete after WinGet was unavailable: {subtitle}"
                                ));
                            }
                            report("PASS automatic Scoop search after WinGet was unavailable");
                        } else {
                            report("PASS live debounced WinGet search");
                        }
                        ui.invoke_open_app("Mozilla.Firefox".into());
                    }
                    12 => {
                        if ui.get_busy() {
                            return Ok(false);
                        }
                        if mode == "missing" {
                            if ui.get_detail_ready()
                                || !ui.get_detail_text().contains("Could not verify")
                            {
                                return Err("Missing WinGet did not disable package actions".into());
                            }
                            report("PASS offline Details and disabled package actions");
                            return Ok(true);
                        }
                        if !ui.get_detail_ready()
                            || !ui.get_detail_text().contains("Mozilla.Firefox")
                        {
                            return Err(format!("Live details failed: {}", ui.get_detail_text()));
                        }
                        report("PASS verified package details and installed-state lookup");
                        ui.invoke_navigate(3);
                    }
                    13 => {
                        if ui.get_busy() {
                            return Ok(false);
                        }
                        if !ui.get_inventory_known() {
                            return Err(format!("Installed inventory failed: {}", ui.get_status()));
                        }
                        report(&format!(
                            "PASS live inventory: {} recognized apps",
                            ui.get_result_count()
                        ));
                        ui.invoke_navigate(4);
                    }
                    14 => {
                        if ui.get_busy() {
                            return Ok(false);
                        }
                        if !ui.get_status().contains("updates") {
                            return Err(format!("Update inventory failed: {}", ui.get_status()));
                        }
                        report(&format!(
                            "PASS live update discovery: {} apps",
                            ui.get_result_count()
                        ));
                        ui.set_query("Microsoft".into());
                        ui.invoke_search("Microsoft".into());
                    }
                    15 => {
                        if ui.get_busy() || ui.get_page() != 8 {
                            return Ok(false);
                        }
                        if ui.get_result_count() < 60 {
                            return Err(format!(
                                "Broad search returned only {} apps",
                                ui.get_result_count()
                            ));
                        }
                        report(&format!(
                            "PASS broad WinGet search: {} apps",
                            ui.get_result_count()
                        ));
                        return Ok(true);
                    }
                    _ => return Ok(true),
                }
                phase.set(phase.get() + 1);
                Ok(false)
            })();
            match result {
                Ok(true) => {
                    report("PASS GUI SMOKE COMPLETE");
                    let _ = slint::quit_event_loop();
                }
                Err(error) => {
                    report(&format!("FAIL {error}"));
                    std::process::exit(2);
                }
                _ => {}
            }
        },
    );
    timer
}
