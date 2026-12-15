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
    gen_btn: gtk4::Button,
    copy_btn: gtk4::Button,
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
    folders_header: gtk4::Label,
    side_labels: Vec<gtk4::Label>,
    editor: Rc<Editor>,
    // unlock page widgets (for lock/lang actions)
    pw_entry: gtk4::PasswordEntry,
    pw2_entry: gtk4::PasswordEntry,
    pin_entry: gtk4::PasswordEntry,
    unlock_status: gtk4::Label,
    subtitle: gtk4::Label,
    unlock_btn: gtk4::Button,
    search_entry: gtk4::SearchEntry,
    new_btn: gtk4::Button,
    gen_btn: gtk4::Button,
    sync_btn: gtk4::Button,
    save_btn: gtk4::Button,
    delete_btn: gtk4::Button,
    restore_btn: gtk4::Button,
    purge_btn: gtk4::Button,
    lang_btn: gtk4::Button,
    lock_btn: gtk4::Button,
    // update banner + header check button
    update_bar: gtk4::Box,
    update_label: gtk4::Label,
    update_apply_btn: gtk4::Button,
    update_later_btn: gtk4::Button,
    check_update_btn: gtk4::Button,
    update_pending: std::sync::Arc<std::sync::Mutex<Option<crate::update::UpdateInfo>>>,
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

/// Pick the first icon name (most-preferred first) that exists in the
/// current icon theme. Icon names differ between Adwaita versions (e.g.
/// `object-locked-symbolic` in old themes vs `dialog-password-symbolic`
/// in Adwaita 51+), so every icon is referenced through a fallback chain
/// instead of a single hard-coded name. Set `HUSH_GUI_CHECK_ICONS=1` to
/// log the resolved choice for every icon while debugging.
fn resolve_icon(names: &[&'static str]) -> &'static str {
    let theme = gtk4::IconTheme::default();
    for name in names {
        if theme.has_icon(name) {
            if std::env::var_os("HUSH_GUI_CHECK_ICONS").is_some() {
                eprintln!("[icon] {names:?} -> {name}");
            }
            return name;
        }
    }
    if std::env::var_os("HUSH_GUI_CHECK_ICONS").is_some() {
        eprintln!("[icon] WARNING none of {names:?} found in theme, using first");
    }
    names.first().copied().unwrap_or("missing-image-symbolic")
}

/// A symbolic (monochrome) Adwaita icon. The GUI uses system symbolic
/// icons everywhere — no emoji and no decorative Unicode symbols.
fn symbolic(names: &[&'static str], pixel_size: i32) -> gtk4::Image {
    let img = gtk4::Image::from_icon_name(resolve_icon(names));
    img.set_pixel_size(pixel_size);
    img
}

/// Button with a symbolic icon plus a text label.
///
/// NOTE: `gtk_button_set_icon_name` replaces the button's child with a bare
/// image and a later `gtk_button_set_label` replaces it again with a bare
/// label — combining the two setters silently drops the icon (this was the
/// "icons don't show on some buttons" bug). Build the child explicitly as
/// a horizontal box instead; [`set_button_text`] updates its label in place
/// so language toggles keep the icon.
fn icon_button(names: &[&'static str], label: &str) -> gtk4::Button {
    let b = gtk4::Button::new();
    let bx = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    bx.set_halign(gtk4::Align::Center);
    bx.append(&symbolic(names, 16));
    bx.append(&lbl(label));
    b.set_child(Some(&bx));
    b
}

/// Update a button's text without destroying an icon child built by
/// [`icon_button`]. Plain label buttons (no box child) fall back to
/// `set_label`.
fn set_button_text(btn: &gtk4::Button, text: &str) {
    if let Some(child) = btn.child() {
        if let Ok(bx) = child.clone().downcast::<gtk4::Box>() {
            let mut cur = bx.first_child();
            while let Some(w) = cur {
                if let Ok(l) = w.clone().downcast::<gtk4::Label>() {
                    l.set_text(text);
                    return;
                }
                cur = w.next_sibling();
            }
            return;
        }
    }
    btn.set_label(text);
}

/// Borderless, icon-only button with a tooltip (editor mini-actions).
fn icon_only_button(names: &[&'static str], tooltip: &str) -> gtk4::Button {
    let b = gtk4::Button::new();
    b.set_icon_name(resolve_icon(names));
    b.set_tooltip_text(Some(tooltip));
    b.add_css_class("flat");
    b
}

fn kind_labels(lang: Lang) -> [&'static str; 5] {
    [
        t(lang, "login"),
        t(lang, "note"),
        t(lang, "card"),
        t(lang, "identity"),
        t(lang, "totp"),
    ]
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
    let lock_btn = icon_button(
        &["object-locked-symbolic", "dialog-password-symbolic"],
        lock_label(lang0),
    );
    let check_update_btn = icon_only_button(
        &[
            "software-update-available-symbolic",
            "view-refresh-symbolic",
        ],
        t(lang0, "check_updates"),
    );
    header.pack_end(&lang_btn);
    header.pack_end(&lock_btn);
    header.pack_end(&check_update_btn);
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
    // Update banner (hidden until a newer release is found).
    let update_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    update_bar.set_visible(false);
    let update_label = lbl("");
    update_label.set_hexpand(true);
    let update_apply_btn = icon_button(
        &["software-update-available-symbolic"],
        t(lang0, "update_now"),
    );
    let update_later_btn = gtk4::Button::with_label(t(lang0, "update_later"));
    update_bar.append(&update_label);
    update_bar.append(&update_apply_btn);
    update_bar.append(&update_later_btn);

    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    vbox.set_margin_start(6);
    vbox.set_margin_end(6);
    vbox.set_margin_bottom(6);
    vbox.append(&header);
    vbox.append(&update_bar);
    vbox.append(&stack);
    vbox.append(&status);
    window.set_content(Some(&vbox));

    // ---------- Unlock page ----------
    let unlock_box = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    unlock_box.set_halign(gtk4::Align::Center);
    unlock_box.set_valign(gtk4::Align::Center);
    let title_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    title_row.set_halign(gtk4::Align::Center);
    title_row.append(&symbolic(
        &["object-locked-symbolic", "dialog-password-symbolic"],
        40,
    ));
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
    pw_entry.set_show_peek_icon(true);
    pw_entry.set_placeholder_text(Some(t(lang0, "master_password")));
    pw_entry.set_size_request(340, -1);
    let pw2_entry = gtk4::PasswordEntry::new();
    pw2_entry.set_show_peek_icon(true);
    pw2_entry.set_placeholder_text(Some(t(lang0, "confirm_password")));
    pw2_entry.set_visible(!vault_exists);
    let pin_entry = gtk4::PasswordEntry::new();
    pin_entry.set_show_peek_icon(true);
    pin_entry.set_placeholder_text(Some(t(lang0, "pin")));
    pin_entry.set_visible(vault_exists);
    let unlock_btn = icon_button(
        &["object-unlocked-symbolic", "dialog-password-symbolic"],
        t(lang0, "unlock"),
    );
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
        ("all_items", &["view-list-symbolic"][..]),
        (
            "favorites",
            &[
                "starred-symbolic",
                "star-filled-symbolic",
                "non-starred-symbolic",
            ][..],
        ),
        ("trash", &["user-trash-symbolic"][..]),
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
    let new_btn = icon_button(
        &["list-add-symbolic", "document-new-symbolic"],
        t(lang0, "new_item"),
    );
    let gen_btn = icon_button(&["dialog-password-symbolic"], t(lang0, "generate"));
    let sync_btn = icon_button(&["view-refresh-symbolic"], t(lang0, "sync_now"));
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

    let kind_model = gtk4::StringList::new(&kind_labels(lang0));
    let ed_kind = gtk4::DropDown::new(Some(kind_model), None::<gtk4::Expression>);
    let ed_title = gtk4::Entry::new();
    ed_title.set_placeholder_text(Some(t(lang0, "title")));
    let ed_username = gtk4::Entry::new();
    ed_username.set_placeholder_text(Some(t(lang0, "username")));
    let ed_password = gtk4::PasswordEntry::new();
    ed_password.set_show_peek_icon(true);
    ed_password.set_placeholder_text(Some(t(lang0, "password")));
    let ed_strength = lbl("");
    let pw_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let ed_password_clone = ed_password.clone();
    pw_row.append(&ed_password_clone);
    let ed_gen_btn = icon_only_button(&["view-refresh-symbolic"], t(lang0, "generate_password"));
    let ed_copy_btn = icon_only_button(&["edit-copy-symbolic"], t(lang0, "copy_password"));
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
    let save_btn = icon_button(&["document-save-symbolic"], t(lang0, "save"));
    save_btn.add_css_class("suggested-action");
    let delete_btn = icon_button(
        &["edit-delete-symbolic", "user-trash-symbolic"],
        t(lang0, "delete"),
    );
    delete_btn.add_css_class("destructive-action");
    // Trash actions: shown instead of Save/Delete when the selected item is
    // deleted (Restore un-trashes it, Purge removes it permanently).
    let restore_btn = icon_button(
        &["document-revert-symbolic", "edit-undo-symbolic"],
        t(lang0, "restore"),
    );
    restore_btn.set_visible(false);
    let purge_btn = icon_button(&["edit-delete-symbolic"], t(lang0, "purge"));
    purge_btn.add_css_class("destructive-action");
    purge_btn.set_visible(false);
    let btn_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_row.append(&save_btn);
    btn_row.append(&delete_btn);
    btn_row.append(&restore_btn);
    btn_row.append(&purge_btn);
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
        folders_header: folders_header.clone(),
        side_labels,
        editor: Rc::new(Editor {
            kind: ed_kind,
            title: ed_title,
            username: ed_username,
            password: ed_password,
            gen_btn: ed_gen_btn,
            copy_btn: ed_copy_btn,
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
        restore_btn: restore_btn.clone(),
        purge_btn: purge_btn.clone(),
        lang_btn: lang_btn.clone(),
        lock_btn: lock_btn.clone(),
        update_bar: update_bar.clone(),
        update_label: update_label.clone(),
        update_apply_btn: update_apply_btn.clone(),
        update_later_btn: update_later_btn.clone(),
        check_update_btn: check_update_btn.clone(),
        update_pending: std::sync::Arc::new(std::sync::Mutex::new(None)),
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
        state
            .editor
            .gen_btn
            .connect_clicked(move |_| generate_into_editor(&st));
    }
    {
        let st = state.clone();
        state.editor.copy_btn.connect_clicked(move |_| {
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
        state.restore_btn.connect_clicked(move |_| {
            let id = st.current_id.borrow().clone();
            if let Some(id) = id {
                let lang = *st.lang.borrow();
                if let Some(svc) = st.service.borrow_mut().as_mut() {
                    let _ = svc.restore_item(&id);
                }
                clear_editor(&st);
                refresh_list(&st);
                st.status.set_text(t(lang, "restore"));
            }
        });
    }
    {
        let st = state.clone();
        state.purge_btn.connect_clicked(move |_| {
            let id = st.current_id.borrow().clone();
            if let Some(id) = id {
                let lang = *st.lang.borrow();
                if let Some(svc) = st.service.borrow_mut().as_mut() {
                    let _ = svc.purge_item(&id);
                }
                clear_editor(&st);
                refresh_list(&st);
                st.status.set_text(t(lang, "purge"));
            }
        });
    }
    // Enter in any unlock-field submits the unlock attempt.
    for entry in [
        state.pw_entry.clone(),
        state.pw2_entry.clone(),
        state.pin_entry.clone(),
    ] {
        let st = state.clone();
        entry.connect_activate(move |_| do_unlock(&st));
    }
    {
        let st = state.clone();
        state.sync_btn.connect_clicked(move |_| do_sync(&st));
    }
    {
        let st = state.clone();
        state
            .check_update_btn
            .connect_clicked(move |_| start_update_check(&st, true));
    }
    {
        let st = state.clone();
        state
            .update_apply_btn
            .connect_clicked(move |_| apply_pending_update(&st));
    }
    {
        let st = state.clone();
        state
            .update_later_btn
            .connect_clicked(move |_| st.update_bar.set_visible(false));
    }
    {
        // Live password-strength feedback while typing.
        let st = state.clone();
        state
            .editor
            .password
            .connect_changed(move |_| update_strength(&st));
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
    // Quiet background update check (unless disabled in settings JSON).
    if state.settings.borrow().update_check {
        start_update_check(&state, false);
    }
    state.pw_entry.grab_focus();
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
    set_button_text(&st.lock_btn, lock_label(other));
    let exists = st.vault_path.exists()
        && std::fs::metadata(&st.vault_path)
            .map(|m| m.len() > 0)
            .unwrap_or(false);
    st.subtitle
        .set_text(t(other, if exists { "unlock" } else { "create_vault" }));
    set_button_text(&st.unlock_btn, t(other, "unlock"));
    st.pw_entry
        .set_placeholder_text(Some(t(other, "master_password")));
    st.pw2_entry
        .set_placeholder_text(Some(t(other, "confirm_password")));
    st.pin_entry.set_placeholder_text(Some(t(other, "pin")));
    st.search_entry
        .set_placeholder_text(Some(t(other, "search")));
    set_button_text(&st.new_btn, t(other, "new_item"));
    set_button_text(&st.gen_btn, t(other, "generate"));
    set_button_text(&st.sync_btn, t(other, "sync_now"));
    set_button_text(&st.save_btn, t(other, "save"));
    set_button_text(&st.delete_btn, t(other, "delete"));
    set_button_text(&st.restore_btn, t(other, "restore"));
    set_button_text(&st.purge_btn, t(other, "purge"));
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
    st.folders_header.set_text(t(other, "folder"));
    st.editor
        .gen_btn
        .set_tooltip_text(Some(t(other, "generate_password")));
    st.editor
        .copy_btn
        .set_tooltip_text(Some(t(other, "copy_password")));
    st.check_update_btn
        .set_tooltip_text(Some(t(other, "check_updates")));
    set_button_text(&st.update_apply_btn, t(other, "update_now"));
    st.update_later_btn.set_label(t(other, "update_later"));
    {
        // Rebuild the kind dropdown in the new language, keep selection.
        let sel = st.editor.kind.selected();
        let model = gtk4::StringList::new(&kind_labels(other));
        st.editor.kind.set_model(Some(&model));
        st.editor.kind.set_selected(sel);
    }
    if let Some(info) = st.update_pending.lock().unwrap().clone() {
        st.update_label.set_text(&format!(
            "{}: v{}",
            t(other, "update_available"),
            info.version
        ));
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
        let lang = *st.lang.borrow();
        format!(
            "{}: {}",
            t(lang, "attachments"),
            item.attachments
                .iter()
                .map(|a| a.filename.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    ed.attachments.set_text(&att);
    // Trashed item: offer Restore / Purge instead of Save / Delete.
    st.save_btn.set_visible(!item.deleted);
    st.delete_btn.set_visible(!item.deleted);
    st.restore_btn.set_visible(item.deleted);
    st.purge_btn.set_visible(item.deleted);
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
    st.save_btn.set_visible(true);
    st.delete_btn.set_visible(true);
    st.restore_btn.set_visible(false);
    st.purge_btn.set_visible(false);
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
            title_row.append(&symbolic(
                &[
                    "starred-symbolic",
                    "star-filled-symbolic",
                    "non-starred-symbolic",
                ],
                14,
            ));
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
        let btn = icon_button(&["folder-symbolic"], &f);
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
    // Move the service into a worker thread so network waits (up to the
    // HTTP timeout per provider) never freeze the UI. A second click while
    // syncing finds `None` here and returns immediately.
    let Some(mut svc) = st.service.borrow_mut().take() else {
        return;
    };
    set_status(st, &format!("{}…", t(lang, "sync_now")));
    type SyncOutcome = (
        VaultService,
        Vec<(String, Result<hush_vault::MergeStats, hush_sync::SyncError>)>,
        Settings,
    );
    let shared: std::sync::Arc<std::sync::Mutex<Option<SyncOutcome>>> =
        std::sync::Arc::new(std::sync::Mutex::new(None));
    let shared2 = shared.clone();
    std::thread::spawn(move || {
        let results = hush_sync::sync_all(&mut svc, &providers, &mut settings.last_sync);
        *shared2.lock().unwrap() = Some((svc, results, settings));
    });
    let st2 = st.clone();
    gtk4::glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
        let done = shared.lock().unwrap().take();
        match done {
            None => gtk4::glib::ControlFlow::Continue,
            Some((svc, results, settings)) => {
                let _ = crate::handlers::save_settings(&st2.vault_path, &settings);
                *st2.settings.borrow_mut() = settings;
                *st2.service.borrow_mut() = Some(svc);
                let lang = *st2.lang.borrow();
                if results.is_empty() {
                    set_status(&st2, t(lang, "add_provider_hint"));
                } else {
                    let all_ok = results.iter().all(|(_, r)| r.is_ok());
                    let mut lines =
                        vec![t(lang, if all_ok { "synced" } else { "sync_failed" }).to_string()];
                    for (name, r) in &results {
                        match r {
                            Ok(m) => lines.push(format!(
                                "OK {name}: +{} ~{}",
                                m.pulled_new, m.applied_updates
                            )),
                            Err(e) => lines.push(format!("Error {name}: {e}")),
                        }
                    }
                    set_status(&st2, &lines.join("  "));
                }
                refresh_list(&st2);
                gtk4::glib::ControlFlow::Break
            }
        }
    });
}

/// Background GitHub release check. `manual` controls whether an
/// up-to-date/failed outcome is shown in the status line (startup checks
/// stay silent unless a newer release exists). GTK widgets are not `Send`,
/// so the worker reports through an mpsc channel polled on the main loop.
fn start_update_check(st: &State, manual: bool) {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(crate::update::check_latest());
    });
    let pending = st.update_pending.clone();
    let bar = st.update_bar.clone();
    let label = st.update_label.clone();
    let status = st.status.clone();
    let lang = *st.lang.borrow();
    if manual {
        status.set_text(t(lang, "update_checking"));
    }
    let started = std::time::Instant::now();
    gtk4::glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
        match rx.try_recv() {
            Ok(Ok(Some(info))) => {
                label.set_text(&format!(
                    "{}: v{}",
                    t(lang, "update_available"),
                    info.version
                ));
                *pending.lock().unwrap() = Some(info);
                bar.set_visible(true);
                gtk4::glib::ControlFlow::Break
            }
            Ok(Ok(None)) => {
                if manual {
                    status.set_text(t(lang, "update_up_to_date"));
                }
                gtk4::glib::ControlFlow::Break
            }
            Ok(Err(e)) => {
                if manual {
                    status.set_text(&format!("{}: {e}", t(lang, "update_failed")));
                }
                gtk4::glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                if started.elapsed() > std::time::Duration::from_secs(60) {
                    if manual {
                        status.set_text(t(lang, "update_failed"));
                    }
                    gtk4::glib::ControlFlow::Break
                } else {
                    gtk4::glib::ControlFlow::Continue
                }
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => gtk4::glib::ControlFlow::Break,
        }
    });
}

/// "Update now" from the banner: download + stage in a worker thread, then
/// quit — the detached helper applies the update and relaunches us.
fn apply_pending_update(st: &State) {
    let Some(info) = st.update_pending.lock().unwrap().clone() else {
        return;
    };
    let lang = *st.lang.borrow();
    st.update_bar.set_visible(false);
    set_status(st, t(lang, "update_downloading"));
    let window = st.window.clone();
    let status = st.status.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(crate::update::apply(&info));
    });
    gtk4::glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
        match rx.try_recv() {
            Ok(Ok(())) => {
                // Helper (already spawned) waits for our PID, applies the
                // update and relaunches the app — just quit now.
                if let Some(app) = window.application() {
                    app.quit();
                } else {
                    std::process::exit(0);
                }
                gtk4::glib::ControlFlow::Break
            }
            Ok(Err(e)) => {
                status.set_text(&format!("{}: {e}", t(lang, "update_failed")));
                gtk4::glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => gtk4::glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => gtk4::glib::ControlFlow::Break,
        }
    });
}
