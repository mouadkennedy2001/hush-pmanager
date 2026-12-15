//! hush-pmanager GUI — GNOME-style GTK4 + libadwaita (Adwaita) interface.
//! Build on Linux: `sudo apt install libgtk-4-dev libadwaita-1-dev` then
//! `cargo run --features gui`. On Windows use MSYS2 (see README).
//! The GUI is a thin view over `hush-vault`; all crypto/storage lives in
//! the platform-independent crates, so behaviour matches the CLI exactly.

use adw::prelude::*;
use gtk4::prelude::*;
use hush_i18n::{t, Lang, FONT_STACK};
use hush_model::{ItemKind, Settings, VaultItem};
use hush_vault::VaultService;
use libadwaita as adw;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, PartialEq)]
enum Filter {
    All,
    Favorites,
    Trash,
    Folder(String),
}

struct Editor {
    kind: gtk4::DropDown,
    title: gtk4::Entry,
    username: gtk4::Entry,
    password: gtk4::PasswordEntry,
    url: gtk4::Entry,
    totp: gtk4::Entry,
    folder: gtk4::Entry,
    tags: gtk4::Entry,
    favorite: gtk4::CheckButton,
    notes: gtk4::TextView,
    attachments: gtk4::Label,
    strength: gtk4::Label,
}

/// Everything shared between the view builders and the callbacks.
#[derive(Clone)]
struct State {
    service: Rc<RefCell<Option<VaultService>>>,
    settings: Rc<RefCell<Settings>>,
    lang: Rc<RefCell<Lang>>,
    filter: Rc<RefCell<Filter>>,
    query: Rc<RefCell<String>>,
    current_id: Rc<RefCell<Option<String>>>,
    row_ids: Rc<RefCell<Vec<String>>>,
    vault_path: PathBuf,
    window: adw::ApplicationWindow,
    stack: gtk4::Stack,
    status: gtk4::Label,
    list_box: gtk4::ListBox,
    folders_box: gtk4::Box,
    side_labels: Vec<gtk4::Label>,
    editor: Rc<Editor>,
    // unlock page widgets (for lock/lang actions)
    pw_entry: gtk4::PasswordEntry,
    pw2_entry: gtk4::PasswordEntry,
    pin_entry: gtk4::Entry,
    unlock_status: gtk4::Label,
    subtitle: gtk4::Label,
    unlock_btn: gtk4::Button,
    search_entry: gtk4::SearchEntry,
    new_btn: gtk4::Button,
    gen_btn: gtk4::Button,
    sync_btn: gtk4::Button,
    save_btn: gtk4::Button,
    delete_btn: gtk4::Button,
    lang_btn: gtk4::Button,
    lock_btn: gtk4::Button,
}

fn css() -> String {
    format!(
        "window {{ font-family: {FONT_STACK}; }} \
         .title-big {{ font-size: 26px; font-weight: 800; }} \
         .subtitle {{ opacity: 0.7; }} \
         .sidebar {{ background: alpha(@window_fg_color, 0.045); }} \
         entry, textview {{ border-radius: 9px; }}"
    )
}

fn lbl(text: &str) -> gtk4::Label {
    let l = gtk4::Label::new(Some(text));
    l.set_xalign(0.0);
    l
}

/// A symbolic (monochrome) Adwaita icon. The GUI uses system symbolic
/// icons everywhere — no emoji and no decorative Unicode symbols.
fn symbolic(name: &str, pixel_size: i32) -> gtk4::Image {
    let img = gtk4::Image::from_icon_name(name);
    img.set_pixel_size(pixel_size);
    img
}

/// Button with a symbolic icon plus a text label.
fn icon_button(icon: &str, label: &str) -> gtk4::Button {
    let b = gtk4::Button::new();
    b.set_icon_name(icon);
    b.set_label(label);
    b
}

fn lock_label(lang: Lang) -> &'static str {
    match lang {
        Lang::Ar => "قفل",
        Lang::En => "Lock",
    }
}

/// When running from the packaged Windows layout
/// (`<root>\bin\hush-pmanager.exe` with DLLs in `bin\`, data in `share\`
/// and `lib\`), point GTK/GLib at the bundled data dirs so symbolic icons,
/// GSettings schemas and pixbuf loaders are found without a system MSYS2.
/// On a normal Linux install this resolves to the standard prefixes and is
/// a no-op in practice (guarded by `is_dir` + unset-env checks).
fn setup_bundled_data_dirs() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(root) = exe.parent().and_then(|bin| bin.parent()) else {
        return;
    };
    let share = root.join("share");
    if share.is_dir() && std::env::var_os("XDG_DATA_DIRS").is_none() {
        std::env::set_var("XDG_DATA_DIRS", share);
    }
    let loaders = root
        .join("lib")
        .join("gdk-pixbuf-2.0")
        .join("2.10.0")
        .join("loaders");
    if loaders.is_dir() && std::env::var_os("GDK_PIXBUF_MODULEDIR").is_none() {
        std::env::set_var("GDK_PIXBUF_MODULEDIR", loaders);
    }
}

pub fn run(vault_arg: Option<PathBuf>) {
    setup_bundled_data_dirs();
    let app = adw::Application::builder()
        .application_id("io.github.hush_pmanager.Hush")
        .flags(gtk4::gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    // Accept `--vault <path>` (already parsed by main) instead of GApplication
    // rejecting it as an unknown option and exiting before any window opens.
    app.add_main_option(
        "vault",
        gtk4::glib::Char(0),
        gtk4::glib::OptionFlags::empty(),
        gtk4::glib::OptionArg::String,
        "Path to the vault database",
        Some("FILE"),
    );
    // Launches with extra tokens (e.g. the `gui` subcommand) arrive here:
    // just show the window.
    app.connect_command_line(|app, _cmdline| {
        app.activate();
        0
    });
    app.connect_activate(move |app| {
        // Single-instance: a second launch forwards here — reuse the window.
        if let Some(w) = app.active_window() {
            w.present();
            return;
        }
        let vault_path = vault_arg
            .clone()
            .unwrap_or_else(|| crate::handlers::default_vault_path(None));
        let window = build_ui(app, vault_path);
        window.present();
    });
    app.run();
}

#[allow(deprecated)] // StyleContext::add_provider_for_display (deprecated in GTK 4.24, still the portable way)
fn build_ui(app: &adw::Application, vault_path: PathBuf) -> adw::ApplicationWindow {
    let provider = gtk4::CssProvider::new();
    provider.load_from_data(&css());
    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::StyleContext::add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let settings0 = crate::handlers::load_settings(&vault_path);
    let lang0 = Lang::resolve(&settings0.language);
    let vault_exists = vault_path.exists()
        && std::fs::metadata(&vault_path)
            .map(|m| m.len() > 0)
            .unwrap_or(false);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Hush — Password Manager")
        .default_width(1180)
        .default_height(760)
        .build();
    let header = adw::HeaderBar::new();
    let lang_btn = gtk4::Button::with_label(match lang0 {
        Lang::Ar => "EN",
        Lang::En => "عربي",
    });
    let lock_btn = icon_button("object-locked-symbolic", lock_label(lang0));
    header.pack_end(&lang_btn);
    header.pack_end(&lock_btn);
    // NOTE: AdwApplicationWindow rejects gtk_window_set_titlebar() with a
    // fatal error, so the header bar lives at the top of the content instead
    // (the OS/Wayland titlebar shows the window title separately).
    if lang0.is_rtl() {
        window.set_direction(gtk4::TextDirection::Rtl);
    }

    let stack = gtk4::Stack::new();
    stack.set_transition_type(gtk4::StackTransitionType::SlideLeftRight);
    let status = lbl("");
    status.add_css_class("subtitle");
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    vbox.set_margin_start(6);
    vbox.set_margin_end(6);
    vbox.set_margin_bottom(6);
    vbox.append(&header);
    vbox.append(&stack);
    vbox.append(&status);
    window.set_content(Some(&vbox));

    // ---------- Unlock page ----------
    let unlock_box = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    unlock_box.set_halign(gtk4::Align::Center);
    unlock_box.set_valign(gtk4::Align::Center);
    let title_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    title_row.set_halign(gtk4::Align::Center);
    title_row.append(&symbolic("object-locked-symbolic", 40));
    let title_lbl = gtk4::Label::new(Some("Hush"));
    title_lbl.add_css_class("title-big");
    title_row.append(&title_lbl);
    let subtitle = lbl(t(
        lang0,
        if vault_exists {
            "unlock"
        } else {
            "create_vault"
        },
    ));
    let pw_entry = gtk4::PasswordEntry::new();
    pw_entry.set_placeholder_text(Some(t(lang0, "master_password")));
    pw_entry.set_size_request(340, -1);
    let pw2_entry = gtk4::PasswordEntry::new();
    pw2_entry.set_placeholder_text(Some(t(lang0, "confirm_password")));
    pw2_entry.set_visible(!vault_exists);
    let pin_entry = gtk4::Entry::new();
    pin_entry.set_placeholder_text(Some(t(lang0, "pin")));
    pin_entry.set_visible(vault_exists);
    let unlock_btn = gtk4::Button::with_label(t(lang0, "unlock"));
    unlock_btn.add_css_class("suggested-action");
    let unlock_status = lbl("");
    unlock_box.append(&title_row);
    unlock_box.append(&subtitle);
    unlock_box.append(&pw_entry);
    unlock_box.append(&pw2_entry);
    unlock_box.append(&pin_entry);
    unlock_box.append(&unlock_btn);
    unlock_box.append(&unlock_status);
    stack.add_titled(&unlock_box, Some("unlock"), "Unlock");

    // ---------- Main page ----------
    let main_h = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    let sidebar = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    sidebar.add_css_class("sidebar");
    sidebar.set_margin_top(12);
    sidebar.set_margin_bottom(12);
    sidebar.set_margin_start(12);
    sidebar.set_margin_end(12);
    sidebar.set_size_request(230, -1);
    let side_list = gtk4::ListBox::new();
    side_list.add_css_class("navigation-sidebar");
    let mut side_labels: Vec<gtk4::Label> = Vec::new();
    for (key, icon) in [
        ("all_items", "view-list-symbolic"),
        ("favorites", "star-filled-symbolic"),
        ("trash", "user-trash-symbolic"),
    ] {
        let row = gtk4::ListBoxRow::new();
        let h = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        h.append(&symbolic(icon, 16));
        let l = lbl(t(lang0, key));
        h.append(&l);
        row.set_child(Some(&h));
        side_list.append(&row);
        side_labels.push(l);
    }
    let folders_header = lbl(t(lang0, "folder"));
    folders_header.add_css_class("subtitle");
    let folders_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    sidebar.append(&side_list);
    sidebar.append(&folders_header);
    sidebar.append(&folders_box);
    let sidebar_sw = gtk4::ScrolledWindow::new();
    sidebar_sw.set_child(Some(&sidebar));
    sidebar_sw.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    sidebar_sw.set_size_request(230, -1);
    main_h.append(&sidebar_sw);

    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_hexpand(true);
    let toolbar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let search_entry = gtk4::SearchEntry::new();
    search_entry.set_placeholder_text(Some(t(lang0, "search")));
    search_entry.set_hexpand(true);
    let new_btn = gtk4::Button::with_label(t(lang0, "new_item"));
    let gen_btn = gtk4::Button::with_label(t(lang0, "generate"));
    let sync_btn = gtk4::Button::with_label(t(lang0, "sync_now"));
    toolbar.append(&search_entry);
    toolbar.append(&new_btn);
    toolbar.append(&gen_btn);
    toolbar.append(&sync_btn);
    content.append(&toolbar);

    let split = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    split.set_hexpand(true);
    split.set_vexpand(true);
    let list_box = gtk4::ListBox::new();
    list_box.add_css_class("boxed-list");
    let list_sw = gtk4::ScrolledWindow::new();
    list_sw.set_child(Some(&list_box));
    list_sw.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    list_sw.set_size_request(330, -1);
    split.append(&list_sw);

    let kind_model = gtk4::StringList::new(&["login", "note", "card", "identity", "totp"]);
    let ed_kind = gtk4::DropDown::new(Some(kind_model), None::<gtk4::Expression>);
    let ed_title = gtk4::Entry::new();
    ed_title.set_placeholder_text(Some(t(lang0, "title")));
    let ed_username = gtk4::Entry::new();
    ed_username.set_placeholder_text(Some(t(lang0, "username")));
    let ed_password = gtk4::PasswordEntry::new();
    ed_password.set_placeholder_text(Some(t(lang0, "password")));
    let ed_strength = lbl("");
    let pw_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let ed_password_clone = ed_password.clone();
    pw_row.append(&ed_password_clone);
    let ed_gen_btn = gtk4::Button::with_label("🎲");
    let ed_copy_btn = gtk4::Button::with_label("⧉");
    pw_row.append(&ed_gen_btn);
    pw_row.append(&ed_copy_btn);
    let ed_url = gtk4::Entry::new();
    ed_url.set_placeholder_text(Some(t(lang0, "url")));
    let ed_totp = gtk4::Entry::new();
    ed_totp.set_placeholder_text(Some(t(lang0, "totp_secret")));
    let ed_folder = gtk4::Entry::new();
    ed_folder.set_placeholder_text(Some(t(lang0, "folder")));
    let ed_tags = gtk4::Entry::new();
    ed_tags.set_placeholder_text(Some(t(lang0, "tags")));
    let ed_favorite = gtk4::CheckButton::with_label(t(lang0, "favorite"));
    let ed_notes = gtk4::TextView::new();
    let notes_sw = gtk4::ScrolledWindow::new();
    notes_sw.set_child(Some(&ed_notes));
    notes_sw.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    notes_sw.set_size_request(-1, 130);
    let ed_attachments = lbl("");
    let save_btn = gtk4::Button::with_label(t(lang0, "save"));
    save_btn.add_css_class("suggested-action");
    let delete_btn = gtk4::Button::with_label(t(lang0, "delete"));
    delete_btn.add_css_class("destructive-action");
    let btn_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_row.append(&save_btn);
    btn_row.append(&delete_btn);
    let editor_box = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    editor_box.set_hexpand(true);
    editor_box.append(&ed_kind);
    editor_box.append(&ed_title);
    editor_box.append(&ed_username);
    editor_box.append(&pw_row);
    editor_box.append(&ed_strength);
    editor_box.append(&ed_url);
    editor_box.append(&ed_totp);
    editor_box.append(&ed_folder);
    editor_box.append(&ed_tags);
    editor_box.append(&ed_favorite);
    editor_box.append(&notes_sw);
    editor_box.append(&ed_attachments);
    editor_box.append(&btn_row);
    let editor_sw = gtk4::ScrolledWindow::new();
    editor_sw.set_child(Some(&editor_box));
    editor_sw.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    editor_sw.set_hexpand(true);
    split.append(&editor_sw);
    content.append(&split);
    main_h.append(&content);
    stack.add_titled(&main_h, Some("main"), "Vault");
    stack.set_visible_child_name("unlock");

    let state = State {
        service: Rc::new(RefCell::new(None)),
        settings: Rc::new(RefCell::new(settings0)),
        lang: Rc::new(RefCell::new(lang0)),
        filter: Rc::new(RefCell::new(Filter::All)),
        query: Rc::new(RefCell::new(String::new())),
        current_id: Rc::new(RefCell::new(None)),
        row_ids: Rc::new(RefCell::new(Vec::new())),
        vault_path: vault_path.clone(),
        window: window.clone(),
        stack: stack.clone(),
        status: status.clone(),
        list_box: list_box.clone(),
        folders_box: folders_box.clone(),
        side_labels,
        editor: Rc::new(Editor {
            kind: ed_kind,
            title: ed_title,
            username: ed_username,
            password: ed_password,
            url: ed_url,
            totp: ed_totp,
            folder: ed_folder,
            tags: ed_tags,
            favorite: ed_favorite,
            notes: ed_notes,
            attachments: ed_attachments,
            strength: ed_strength,
        }),
        pw_entry: pw_entry.clone(),
        pw2_entry: pw2_entry.clone(),
        pin_entry: pin_entry.clone(),
        unlock_status: unlock_status.clone(),
        subtitle: subtitle.clone(),
        unlock_btn: unlock_btn.clone(),
        search_entry: search_entry.clone(),
        new_btn: new_btn.clone(),
        gen_btn: gen_btn.clone(),
        sync_btn: sync_btn.clone(),
        save_btn: save_btn.clone(),
        delete_btn: delete_btn.clone(),
        lang_btn: lang_btn.clone(),
        lock_btn: lock_btn.clone(),
    };
    // ---------- Callbacks ----------
    {
        let st = state.clone();
        state.unlock_btn.connect_clicked(move |_| do_unlock(&st));
    }
    {
        let st = state.clone();
        lock_btn.connect_clicked(move |_| do_lock(&st));
    }
    {
        let st = state.clone();
        state.lang_btn.connect_clicked(move |_| do_toggle_lang(&st));
    }
    {
        let st = state.clone();
        side_list.connect_row_selected(move |_list, row| {
            let mut f = st.filter.borrow_mut();
            *f = match row.map(|r| r.index()) {
                Some(1) => Filter::Favorites,
                Some(2) => Filter::Trash,
                _ => Filter::All,
            };
            drop(f);
            refresh_list(&st);
        });
    }
    {
        let st = state.clone();
        st.list_box.clone().connect_row_selected(move |_list, row| {
            let idx = row.map(|r| r.index()).unwrap_or(-1) as usize;
            let id = st.row_ids.borrow().get(idx).cloned();
            if let Some(id) = id {
                *st.current_id.borrow_mut() = Some(id.clone());
                let item = {
                    let mut guard = st.service.borrow_mut();
                    guard
                        .as_mut()
                        .and_then(|svc| svc.get_item(&id).ok().flatten())
                };
                if let Some(item) = item {
                    fill_editor(&st, &item);
                }
            }
        });
    }
    {
        let st = state.clone();
        state.search_entry.connect_search_changed(move |e| {
            *st.query.borrow_mut() = e.text().to_string();
            refresh_list(&st);
        });
    }
    {
        let st = state.clone();
        state.new_btn.connect_clicked(move |_| {
            clear_editor(&st);
            st.editor.title.grab_focus();
        });
    }
    {
        let st = state.clone();
        state
            .gen_btn
            .connect_clicked(move |_| generate_into_editor(&st));
    }
    {
        let st = state.clone();
        ed_gen_btn.connect_clicked(move |_| generate_into_editor(&st));
    }
    {
        let st = state.clone();
        ed_copy_btn.connect_clicked(move |_| {
            let pw = st.editor.password.text();
            if pw.is_empty() {
                return;
            }
            let secs = st.settings.borrow().clipboard_clear_seconds;
            let lang = *st.lang.borrow();
            if hush_util::copy_to_clipboard_and_clear(&pw, secs).is_ok() {
                st.status.set_text(t(lang, "copied"));
            }
        });
    }
    {
        let st = state.clone();
        state.save_btn.connect_clicked(move |_| do_save(&st));
    }
    {
        let st = state.clone();
        state.delete_btn.connect_clicked(move |_| {
            let id = st.current_id.borrow().clone();
            if let Some(id) = id {
                let lang = *st.lang.borrow();
                let mut guard = st.service.borrow_mut();
                if let Some(svc) = guard.as_mut() {
                    let _ = svc.delete_item(&id);
                }
                drop(guard);
                clear_editor(&st);
                refresh_list(&st);
                st.status.set_text(t(lang, "deleted"));
            }
        });
    }
    {
        let st = state.clone();
        state.sync_btn.connect_clicked(move |_| do_sync(&st));
    }
    // Auto-lock watcher (locks the key in memory; UI returns to unlock page).
    {
        let st = state.clone();
        gtk4::glib::timeout_add_seconds_local(15, move || {
            let lang = *st.lang.borrow();
            let expired = {
                let mut guard = st.service.borrow_mut();
                match guard.as_mut() {
                    Some(svc) => svc.lock_if_expired(),
                    None => false,
                }
            };
            if expired {
                clear_editor(&st);
                st.editor.password.set_text("");
                st.stack.set_visible_child_name("unlock");
                st.status.set_text(t(lang, "locked"));
            }
            gtk4::glib::ControlFlow::Continue
        });
    }
    window
}
// ================= Helpers =================

fn set_status(st: &State, text: &str) {
    st.status.set_text(text);
    st.unlock_status.set_text(text);
}

fn do_unlock(st: &State) {
    let lang = *st.lang.borrow();
    let pw = st.pw_entry.text();
    let pw2 = st.pw2_entry.text();
    let pin = st.pin_entry.text();
    let params = crate::handlers::kdf_params();
    let exists = st.vault_path.exists()
        && std::fs::metadata(&st.vault_path)
            .map(|m| m.len() > 0)
            .unwrap_or(false);
    let attempt: Result<VaultService, String> = if exists && !pin.is_empty() {
        VaultService::unlock_with_pin(&st.vault_path, &pin, &params)
            .or_else(|_| VaultService::open_or_create(&st.vault_path, &pw, &params))
            .map_err(|e| e.to_string())
    } else if !exists {
        if pw.is_empty() {
            Err("password required".into())
        } else if pw != pw2 {
            Err("passwords do not match".into())
        } else {
            VaultService::open_or_create(&st.vault_path, &pw, &params).map_err(|e| e.to_string())
        }
    } else {
        VaultService::open_or_create(&st.vault_path, &pw, &params).map_err(|e| e.to_string())
    };
    match attempt {
        Ok(mut svc) => {
            let mins = st.settings.borrow().auto_lock_minutes;
            svc.set_auto_lock(Duration::from_secs(mins * 60));
            *st.service.borrow_mut() = Some(svc);
            st.pw_entry.set_text("");
            st.pw2_entry.set_text("");
            st.pin_entry.set_text("");
            st.stack.set_visible_child_name("main");
            set_status(st, t(lang, "unlocked"));
            refresh_list(st);
            refresh_folders(st);
        }
        Err(e) => {
            st.unlock_status
                .set_text(&format!("{} ({})", t(lang, "wrong_password"), e));
        }
    }
}

fn do_lock(st: &State) {
    let lang = *st.lang.borrow();
    if let Some(mut svc) = st.service.borrow_mut().take() {
        svc.lock();
    }
    clear_editor(st);
    st.pw_entry.set_text("");
    st.pw2_entry.set_text("");
    st.pin_entry.set_text("");
    st.editor.password.set_text("");
    st.stack.set_visible_child_name("unlock");
    set_status(st, t(lang, "locked"));
}

fn do_toggle_lang(st: &State) {
    let other = st.lang.borrow().other();
    *st.lang.borrow_mut() = other;
    {
        let mut s = st.settings.borrow_mut();
        s.language = other.code().to_string();
        let _ = crate::handlers::save_settings(&st.vault_path, &s);
    }
    st.window.set_direction(if other.is_rtl() {
        gtk4::TextDirection::Rtl
    } else {
        gtk4::TextDirection::Ltr
    });
    st.lang_btn.set_label(match other {
        Lang::Ar => "EN",
        Lang::En => "عربي",
    });
    st.lock_btn.set_label(lock_label(other));
    let exists = st.vault_path.exists()
        && std::fs::metadata(&st.vault_path)
            .map(|m| m.len() > 0)
            .unwrap_or(false);
    st.subtitle
        .set_text(t(other, if exists { "unlock" } else { "create_vault" }));
    st.unlock_btn.set_label(t(other, "unlock"));
    st.pw_entry
        .set_placeholder_text(Some(t(other, "master_password")));
    st.pw2_entry
        .set_placeholder_text(Some(t(other, "confirm_password")));
    st.pin_entry.set_placeholder_text(Some(t(other, "pin")));
    st.search_entry
        .set_placeholder_text(Some(t(other, "search")));
    st.new_btn.set_label(t(other, "new_item"));
    st.gen_btn.set_label(t(other, "generate"));
    st.sync_btn.set_label(t(other, "sync_now"));
    st.save_btn.set_label(t(other, "save"));
    st.delete_btn.set_label(t(other, "delete"));
    st.editor
        .title
        .set_placeholder_text(Some(t(other, "title")));
    st.editor
        .username
        .set_placeholder_text(Some(t(other, "username")));
    st.editor
        .password
        .set_placeholder_text(Some(t(other, "password")));
    st.editor.url.set_placeholder_text(Some(t(other, "url")));
    st.editor
        .totp
        .set_placeholder_text(Some(t(other, "totp_secret")));
    st.editor
        .folder
        .set_placeholder_text(Some(t(other, "folder")));
    st.editor.tags.set_placeholder_text(Some(t(other, "tags")));
    st.editor.favorite.set_label(Some(t(other, "favorite")));
    for (i, key) in ["all_items", "favorites", "trash"].iter().enumerate() {
        if let Some(l) = st.side_labels.get(i) {
            l.set_text(t(other, key));
        }
    }
    refresh_list(st);
}

fn kind_from_index(i: u32) -> ItemKind {
    match i {
        1 => ItemKind::Note,
        2 => ItemKind::Card,
        3 => ItemKind::Identity,
        4 => ItemKind::Totp,
        _ => ItemKind::Login,
    }
}
fn index_from_kind(k: ItemKind) -> u32 {
    match k {
        ItemKind::Login => 0,
        ItemKind::Note => 1,
        ItemKind::Card => 2,
        ItemKind::Identity => 3,
        ItemKind::Totp => 4,
    }
}

fn notes_text(ed: &Editor) -> String {
    let buf = ed.notes.buffer();
    let (start, end) = buf.bounds();
    buf.text(&start, &end, false).to_string()
}

fn fill_editor(st: &State, item: &VaultItem) {
    let ed = &st.editor;
    ed.kind.set_selected(index_from_kind(item.kind));
    ed.title.set_text(&item.title);
    ed.username.set_text(&item.username);
    ed.password.set_text(&item.password);
    ed.url.set_text(&item.url);
    ed.totp.set_text(&item.totp_secret);
    ed.folder.set_text(item.folder.as_deref().unwrap_or(""));
    ed.tags.set_text(&item.tags.join(", "));
    ed.favorite.set_active(item.favorite);
    ed.notes.buffer().set_text(&item.notes);
    let att = if item.attachments.is_empty() {
        String::new()
    } else {
        item.attachments
            .iter()
            .map(|a| format!("📎 {}", a.filename))
            .collect::<Vec<_>>()
            .join("  ")
    };
    ed.attachments.set_text(&att);
    update_strength(st);
}

fn clear_editor(st: &State) {
    *st.current_id.borrow_mut() = None;
    let ed = &st.editor;
    ed.kind.set_selected(0);
    ed.title.set_text("");
    ed.username.set_text("");
    ed.password.set_text("");
    ed.url.set_text("");
    ed.totp.set_text("");
    ed.folder.set_text("");
    ed.tags.set_text("");
    ed.favorite.set_active(false);
    ed.notes.buffer().set_text("");
    ed.attachments.set_text("");
    ed.strength.set_text("");
}

fn update_strength(st: &State) {
    let lang = *st.lang.borrow();
    let pw = st.editor.password.text();
    if pw.is_empty() {
        st.editor.strength.set_text("");
        return;
    }
    let (bits, s) = hush_util::strength(&pw);
    st.editor.strength.set_text(&format!(
        "{}: {} ({} bits)",
        t(lang, "strength"),
        s.label(),
        bits
    ));
}

fn generate_into_editor(st: &State) {
    let pw = hush_util::generate_password(&hush_util::generator::GenOptions::default());
    st.editor.password.set_text(&pw);
    update_strength(st);
}

fn refresh_list(st: &State) {
    // remove old rows
    while let Some(child) = st.list_box.first_child() {
        if let Ok(row) = child.downcast::<gtk4::ListBoxRow>() {
            st.list_box.remove(&row);
        } else {
            break;
        }
    }
    let lang = *st.lang.borrow();
    let query = st.query.borrow().clone();
    let filter = st.filter.borrow().clone();
    let mut items: Vec<VaultItem> = {
        let mut guard = st.service.borrow_mut();
        match guard.as_mut() {
            Some(svc) => svc.list_items(true).unwrap_or_default(),
            None => Vec::new(),
        }
    };
    items.retain(|i| {
        let mode_ok = match &filter {
            Filter::All => !i.deleted,
            Filter::Favorites => !i.deleted && i.favorite,
            Filter::Trash => i.deleted,
            Filter::Folder(f) => !i.deleted && i.folder.as_deref() == Some(f.as_str()),
        };
        mode_ok && i.matches(&query)
    });
    let mut ids: Vec<String> = Vec::new();
    if items.is_empty() {
        let row = gtk4::ListBoxRow::new();
        row.set_child(Some(&lbl(t(lang, "no_items"))));
        st.list_box.append(&row);
        ids.push(String::new());
    }
    for item in &items {
        let row = gtk4::ListBoxRow::new();
        let b = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
        let title_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        if item.favorite {
            title_row.append(&symbolic("star-filled-symbolic", 14));
        }
        title_row.append(&lbl(&item.title));
        let sub_text = [item.username.clone(), item.url.clone()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let sl = lbl(&sub_text);
        sl.add_css_class("subtitle");
        b.append(&title_row);
        b.append(&sl);
        row.set_child(Some(&b));
        st.list_box.append(&row);
        ids.push(item.id.clone());
    }
    *st.row_ids.borrow_mut() = ids;
}

fn refresh_folders(st: &State) {
    while let Some(child) = st.folders_box.first_child() {
        st.folders_box.remove(&child);
    }
    let folders = {
        let mut guard = st.service.borrow_mut();
        match guard.as_mut() {
            Some(svc) => svc.folders().unwrap_or_default(),
            None => Vec::new(),
        }
    };
    for f in folders {
        let stc = st.clone();
        let fname = f.clone();
        let btn = icon_button("folder-symbolic", &f);
        btn.add_css_class("flat");
        btn.connect_clicked(move |_| {
            *stc.filter.borrow_mut() = Filter::Folder(fname.clone());
            refresh_list(&stc);
        });
        st.folders_box.append(&btn);
    }
}

fn do_save(st: &State) {
    let lang = *st.lang.borrow();
    let ed = &st.editor;
    let title = ed.title.text().to_string();
    if title.trim().is_empty() {
        set_status(st, &format!("{}!", t(lang, "title")));
        return;
    }
    let kind = kind_from_index(ed.kind.selected());
    let current = st.current_id.borrow().clone();
    let mut guard = st.service.borrow_mut();
    let Some(svc) = guard.as_mut() else {
        return;
    };
    let mut item = match &current {
        Some(id) => svc
            .get_item(id)
            .ok()
            .flatten()
            .unwrap_or_else(|| VaultItem::new(kind, &title)),
        None => VaultItem::new(kind, &title),
    };
    item.kind = kind;
    item.title = title;
    item.username = ed.username.text().to_string();
    item.password = ed.password.text().to_string();
    item.url = ed.url.text().to_string();
    item.totp_secret = ed.totp.text().to_string();
    let folder = ed.folder.text();
    item.folder = if folder.trim().is_empty() {
        None
    } else {
        Some(folder.trim().to_string())
    };
    item.tags = ed
        .tags
        .text()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    item.favorite = ed.favorite.is_active();
    item.notes = notes_text(ed);
    let saved = if current.is_some() {
        svc.update_item(item)
    } else {
        svc.create_item(item)
    };
    match saved {
        Ok(saved_item) => {
            *st.current_id.borrow_mut() = Some(saved_item.id.clone());
            drop(guard);
            refresh_list(st);
            refresh_folders(st);
            set_status(st, t(lang, "saved"));
        }
        Err(e) => {
            drop(guard);
            set_status(st, &e.to_string());
        }
    }
}

fn do_sync(st: &State) {
    let lang = *st.lang.borrow();
    let mut settings = crate::handlers::load_settings(&st.vault_path);
    if settings.providers.is_empty() {
        set_status(st, t(lang, "add_provider_hint"));
        return;
    }
    let providers = hush_sync::providers_from_configs(&settings.providers);
    let results: Vec<(String, Result<hush_vault::MergeStats, hush_sync::SyncError>)> = {
        let mut guard = st.service.borrow_mut();
        match guard.as_mut() {
            Some(svc) => hush_sync::sync_all(svc, &providers, &mut settings.last_sync),
            None => Vec::new(),
        }
    };
    let _ = crate::handlers::save_settings(&st.vault_path, &settings);
    *st.settings.borrow_mut() = settings;
    let mut lines: Vec<String> = Vec::new();
    for (name, r) in &results {
        match r {
            Ok(m) => lines.push(format!(
                "OK {name}: +{} ~{}",
                m.pulled_new, m.applied_updates
            )),
            Err(e) => lines.push(format!("Error {name}: {e}")),
        }
    }
    let all_ok = results.iter().all(|(_, r)| r.is_ok());
    set_status(st, &lines.join("  "));
    if all_ok {
        let _ = t(lang, "synced");
    } else {
        let _ = t(lang, "sync_failed");
    }
    refresh_list(st);
}
