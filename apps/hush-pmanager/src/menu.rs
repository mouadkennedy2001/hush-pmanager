//! Interactive console menu — shown when the binary is launched with NO
//! subcommand in a non-GUI build (e.g. double-clicking the .exe on Windows).
//!
//! Previously a bare double-click printed the clap help and exited instantly
//! (the window flashed and vanished), which looked like "it doesn't work".
//! This menu instead stays open, lets the user do the common vault jobs, and
//! only exits on an explicit Exit choice or when stdin reaches EOF (so piped
//! scripts terminate instead of spinning).

use crate::cli::Command;
use crate::handlers::{load_settings, run, save_settings};
use hush_i18n::{t, Lang};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

fn bi<'a>(lang: Lang, ar: &'a str, en: &'a str) -> &'a str {
    match lang {
        Lang::Ar => ar,
        Lang::En => en,
    }
}

/// Read one line from stdin. `None` = EOF or read error (caller should exit).
fn ask(prompt: &str) -> Option<String> {
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    let mut buf = String::new();
    match std::io::stdin().read_line(&mut buf) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(buf.trim_end_matches(['\r', '\n']).to_string()),
    }
}

/// Ask for a secret item password: masked prompt on a real terminal, plain
/// line input when stdin is piped (rpassword needs a console there).
fn ask_item_password(lang: Lang) -> Option<String> {
    if let Ok(p) = std::env::var("HUSH_ITEM_PASSWORD") {
        if !p.is_empty() {
            return Some(p);
        }
    }
    let prompt = bi(lang, "كلمة المرور للعنصر: ", "Item password: ");
    if std::io::stdin().is_terminal() {
        match rpassword::prompt_password(prompt) {
            Ok(p) => Some(p),
            Err(_) => ask(prompt),
        }
    } else {
        ask(prompt)
    }
}

fn is_yes(s: &str) -> bool {
    let v = s.trim().to_lowercase();
    v == "y" || v == "yes" || v == "نعم" || v == "ن" || v == "1"
}

fn pause(lang: Lang) {
    if std::io::stdin().is_terminal() {
        let _ = ask(bi(
            lang,
            "\nاضغط Enter للعودة للقائمة…",
            "\nPress Enter to return to the menu…",
        ));
    }
}

#[cfg(windows)]
fn set_utf8_console() {
    // Make Arabic print correctly in legacy consoles (cmd.exe code page).
    unsafe {
        extern "system" {
            fn SetConsoleOutputCP(code_page: u32) -> i32;
        }
        let _ = SetConsoleOutputCP(65001);
    }
}
#[cfg(not(windows))]
fn set_utf8_console() {}

pub fn run_menu(vault_path: PathBuf) {
    set_utf8_console();
    println!(
        "\n{} — {}",
        t(Lang::En, "app_name"),
        t(Lang::Ar, "app_name")
    );
    println!("vault: {}", vault_path.display());

    'outer: loop {
        let settings = load_settings(&vault_path);
        let lang = Lang::resolve(&settings.language);

        println!("\n{}", "─".repeat(46));
        println!("  1  {}", bi(lang, "إضافة عنصر جديد", "Add a new item"));
        println!("  2  {}", bi(lang, "عرض كل العناصر", "List all items"));
        println!("  3  {}", bi(lang, "بحث عن عنصر", "Search items"));
        println!("  4  {}", bi(lang, "عرض عنصر", "Show an item"));
        println!(
            "  5  {}",
            bi(lang, "توليد كلمة مرور قوية", "Generate a strong password")
        );
        println!("  6  {}", bi(lang, "رمز التحقق TOTP", "TOTP code"));
        println!(
            "  7  {}",
            bi(lang, "مزامنة الآن", "Sync now (all providers)")
        );
        println!(
            "  8  {}",
            bi(lang, "إنشاء/فتح الخزنة", "Create or verify the vault")
        );
        println!("  9  {}", bi(lang, "فحص الحالة", "Diagnostics (doctor)"));
        println!(
            " 10  {} [{}]",
            bi(lang, "تبديل اللغة", "Toggle language"),
            bi(lang, "عربي | English", "English | عربي")
        );
        println!("  0  {}", bi(lang, "خروج", "Exit"));
        println!("{}", "─".repeat(46));

        let Some(choice) = ask(bi(
            lang,
            "اختر رقماً ثم Enter: ",
            "Choose a number, then Enter: ",
        )) else {
            break 'outer; // stdin EOF (piped input exhausted) — exit cleanly.
        };
        let choice = choice.trim();

        let mut eof = false;
        match choice {
            "0" | "q" | "quit" | "exit" | "خروج" => break 'outer,
            "1" => {
                let title = ask_or_eof(bi(lang, "العنوان: ", "Title: "), &mut eof);
                if eof {
                    break 'outer;
                }
                let title = title.unwrap_or_default();
                if title.trim().is_empty() {
                    println!(
                        "{}",
                        bi(lang, "أُلغي — العنوان فارغ.", "Cancelled — empty title.")
                    );
                } else {
                    let username = ask_or_eof(
                        bi(lang, "اسم المستخدم (اختياري): ", "Username (optional): "),
                        &mut eof,
                    )
                    .unwrap_or_default();
                    let kind = ask_or_eof(
                        bi(
                            lang,
                            "النوع [login/note/card/identity] (Enter = login): ",
                            "Kind [login/note/card/identity] (Enter = login): ",
                        ),
                        &mut eof,
                    )
                    .unwrap_or_default();
                    let kind = if kind.trim().is_empty() {
                        "login".to_string()
                    } else {
                        kind.trim().to_string()
                    };
                    let url =
                        ask_or_eof(bi(lang, "الرابط (اختياري): ", "URL (optional): "), &mut eof)
                            .unwrap_or_default();
                    let notes = ask_or_eof(
                        bi(lang, "ملاحظات (اختياري): ", "Notes (optional): "),
                        &mut eof,
                    )
                    .unwrap_or_default();
                    let folder = ask_or_eof(
                        bi(lang, "المجلد (اختياري): ", "Folder (optional): "),
                        &mut eof,
                    )
                    .unwrap_or_default();
                    let tags = ask_or_eof(
                        bi(
                            lang,
                            "الوسوم مفصولة بفاصلة (اختياري): ",
                            "Tags, comma separated (optional): ",
                        ),
                        &mut eof,
                    )
                    .unwrap_or_default();
                    let pw_choice = if eof {
                        String::new()
                    } else {
                        ask_or_eof(
                            bi(
                                lang,
                                "كلمة المرور: [1] توليد قوية [2] كتابة كلمة [Enter=توليد]: ",
                                "Password: [1] generate strong [2] type it [Enter=generate]: ",
                            ),
                            &mut eof,
                        )
                        .unwrap_or_default()
                    };
                    let (password, generate) = if pw_choice.trim() == "2" && !eof {
                        match ask_item_password(lang) {
                            Some(p) if !p.is_empty() => (Some(p), false),
                            _ => (None, true),
                        }
                    } else {
                        (None, true)
                    };
                    let favorite = if eof {
                        false
                    } else {
                        let fav =
                            ask_or_eof(bi(lang, "مفضلة؟ (y/n): ", "Favorite? (y/n): "), &mut eof)
                                .unwrap_or_default();
                        is_yes(&fav)
                    };
                    if eof {
                        break 'outer;
                    }
                    exec(
                        Command::Add {
                            title: title.trim().to_string(),
                            kind,
                            username: username.trim().to_string(),
                            password,
                            generate,
                            url: url.trim().to_string(),
                            notes: notes.trim().to_string(),
                            folder: if folder.trim().is_empty() {
                                None
                            } else {
                                Some(folder.trim().to_string())
                            },
                            tags: if tags.trim().is_empty() {
                                None
                            } else {
                                Some(tags.trim().to_string())
                            },
                            favorite,
                            totp: String::new(),
                            card_number: None,
                            card_expiry: None,
                            card_cvc: None,
                            holder: None,
                        },
                        &vault_path,
                        lang,
                    );
                }
            }
            "2" => exec(
                Command::List {
                    trash: false,
                    folder: None,
                    kind: None,
                },
                &vault_path,
                lang,
            ),
            "3" => {
                if let Some(q) = ask_or_eof(bi(lang, "نص البحث: ", "Search text: "), &mut eof)
                {
                    if q.trim().is_empty() {
                        println!("{}", bi(lang, "أُلغي — نص فارغ.", "Cancelled — empty text."));
                    } else {
                        exec(
                            Command::Search {
                                query: q.trim().to_string(),
                            },
                            &vault_path,
                            lang,
                        );
                    }
                }
            }
            "4" => {
                if let Some(id) = ask_or_eof(
                    bi(lang, "العنوان أو معرف العنصر: ", "Item title or id: "),
                    &mut eof,
                ) {
                    if id.trim().is_empty() {
                        println!("{}", bi(lang, "أُلغي — فارغ.", "Cancelled — empty."));
                    } else {
                        let mode = ask_or_eof(
                            bi(
                                lang,
                                "عرض كلمة المرور؟ [1] نعم، إظهار [2] نسخ للحافظة [Enter=إخفاء]: ",
                                "Show password? [1] yes, reveal [2] copy to clipboard [Enter=hide]: ",
                            ),
                            &mut eof,
                        )
                        .unwrap_or_default();
                        exec(
                            Command::Show {
                                id_or_title: id.trim().to_string(),
                                show_password: mode.trim() == "1",
                                copy_password: mode.trim() == "2",
                            },
                            &vault_path,
                            lang,
                        );
                    }
                }
            }
            "5" => {
                let len_s = ask_or_eof(
                    bi(
                        lang,
                        "طول كلمة المرور (Enter = 20): ",
                        "Length (Enter = 20): ",
                    ),
                    &mut eof,
                )
                .unwrap_or_default();
                let passphrase = if eof {
                    false
                } else {
                    let p = ask_or_eof(
                        bi(
                            lang,
                            "عبارة مرور بدل كلمة واحدة؟ (y/n): ",
                            "Passphrase instead? (y/n): ",
                        ),
                        &mut eof,
                    )
                    .unwrap_or_default();
                    is_yes(&p)
                };
                if eof {
                    break 'outer;
                }
                let length: usize = len_s.trim().parse().ok().filter(|n| *n > 0).unwrap_or(20);
                exec(
                    Command::Generate {
                        length,
                        no_symbols: false,
                        no_digits: false,
                        passphrase,
                        words: 5,
                        separator: "-".to_string(),
                    },
                    &vault_path,
                    lang,
                );
            }
            "6" => {
                if let Some(target) = ask_or_eof(
                    bi(
                        lang,
                        "عنوان العنصر أو السر/base32 أو otpauth:// : ",
                        "Item title, secret (base32) or otpauth:// : ",
                    ),
                    &mut eof,
                ) {
                    if target.trim().is_empty() {
                        println!("{}", bi(lang, "أُلغي — فارغ.", "Cancelled — empty."));
                    } else {
                        exec(
                            Command::Totp {
                                id_title_or_secret: target.trim().to_string(),
                                digits: None,
                                period: None,
                            },
                            &vault_path,
                            lang,
                        );
                    }
                }
            }
            "7" => exec(Command::Sync { provider: None }, &vault_path, lang),
            "8" => exec(Command::Init { pin: None }, &vault_path, lang),
            "9" => exec(Command::Doctor, &vault_path, lang),
            "10" => {
                let other = lang.other();
                let mut s = load_settings(&vault_path);
                s.language = other.code().to_string();
                match save_settings(&vault_path, &s) {
                    Ok(()) => println!(
                        "{}",
                        bi(
                            other,
                            "تم تغيير اللغة إلى العربية.",
                            "Language switched to English."
                        )
                    ),
                    Err(e) => eprintln!(
                        "{}: {e}",
                        bi(lang, "تعذّر حفظ الإعدادات", "Could not save settings")
                    ),
                }
            }
            "" => {
                // Bare Enter: just redraw the menu.
                continue 'outer;
            }
            _ => println!(
                "{}",
                bi(
                    lang,
                    "اختيار غير معروف — أدخل رقماً من القائمة أو 0 للخروج.",
                    "Unknown choice — enter a menu number, or 0 to exit."
                )
            ),
        }
        if eof {
            break 'outer;
        }
        pause(lang);
    }

    println!("{}", bi(Lang::En, "إلى اللقاء — Hush", "Goodbye — Hush"));
}

/// `ask` wrapper that records EOF so the caller can break out of the menu.
fn ask_or_eof(prompt: &str, eof: &mut bool) -> Option<String> {
    match ask(prompt) {
        Some(s) => Some(s),
        None => {
            *eof = true;
            None
        }
    }
}

fn exec(cmd: Command, vault_path: &Path, lang: Lang) {
    if let Err(e) = run(cmd, vault_path.to_path_buf()) {
        eprintln!("{}: {e}", bi(lang, "خطأ", "Error"));
    }
}
