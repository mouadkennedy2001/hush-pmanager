//! hush-i18n — full Arabic/English support.
//! Default is "system": detect the OS language; Arabic UI is fully RTL-aware
//! in the GTK layer (GtkTextDirection) and re-lays-out correctly.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ar,
    En,
}
impl Lang {
    pub fn code(&self) -> &'static str {
        match self {
            Lang::Ar => "ar",
            Lang::En => "en",
        }
    }
    pub fn is_rtl(&self) -> bool {
        matches!(self, Lang::Ar)
    }
    pub fn parse(s: &str) -> Option<Lang> {
        let v = s.trim().to_lowercase();
        if v.starts_with("ar") || v == "arabic" {
            Some(Lang::Ar)
        } else if v.starts_with("en") || v == "english" {
            Some(Lang::En)
        } else {
            None
        }
    }
    /// Resolve a setting value ("system"|"ar"|"en") to a concrete language.
    pub fn resolve(setting: &str) -> Lang {
        match Lang::parse(setting) {
            Some(l) => l,
            None => Self::detect_system(),
        }
    }
    pub fn detect_system() -> Lang {
        match sys_locale::get_locale() {
            Some(loc) => Lang::parse(&loc).unwrap_or(Lang::En),
            None => Lang::En,
        }
    }
    pub fn other(&self) -> Lang {
        match self {
            Lang::Ar => Lang::En,
            Lang::En => Lang::Ar,
        }
    }
}

/// Recommended font stack: native Arabic fonts on Linux (Noto Sans Arabic),
/// Segoe UI on Windows (has full Arabic shaping). GTK/Pango handles shaping+RTL.
pub const FONT_STACK: &str =
    "Noto Sans Arabic, Noto Sans, Inter, Cantarell, Segoe UI, Tahoma, sans-serif";

/// Translate a key. Keys are stable identifiers used by CLI + GUI.
pub fn t(lang: Lang, key: &str) -> &str {
    let (ar, en): (&str, &str) = match key {
        "app_name" => ("حشّاش — مدير كلمات المرور", "Hush — Password Manager"),
        "unlock" => ("فتح الخزنة", "Unlock Vault"),
        "create_vault" => ("إنشاء خزنة جديدة", "Create New Vault"),
        "master_password" => ("كلمة المرور الرئيسية", "Master Password"),
        "confirm_password" => ("تأكيد كلمة المرور", "Confirm Password"),
        "pin" => ("PIN (فتح سريع)", "PIN (quick unlock)"),
        "search" => ("بحث…", "Search…"),
        "all_items" => ("كل العناصر", "All Items"),
        "favorites" => ("المفضلة", "Favorites"),
        "trash" => ("سلة المهملات", "Trash"),
        "new_item" => ("عنصر جديد", "New Item"),
        "save" => ("حفظ", "Save"),
        "delete" => ("حذف", "Delete"),
        "generate" => ("توليد", "Generate"),
        "copy_password" => ("نسخ كلمة المرور", "Copy Password"),
        "sync_now" => ("مزامنة الآن", "Sync Now"),
        "settings" => ("الإعدادات", "Settings"),
        "title" => ("العنوان", "Title"),
        "username" => ("اسم المستخدم", "Username"),
        "password" => ("كلمة المرور", "Password"),
        "url" => ("الرابط", "URL"),
        "notes" => ("ملاحظات", "Notes"),
        "totp_secret" => ("سر TOTP", "TOTP Secret"),
        "folder" => ("المجلد", "Folder"),
        "tags" => ("الوسوم (مفصولة بفاصلة)", "Tags (comma separated)"),
        "favorite" => ("مفضلة", "Favorite"),
        "login" => ("تسجيل دخول", "Login"),
        "note" => ("ملاحظة آمنة", "Secure Note"),
        "card" => ("بطاقة", "Card"),
        "identity" => ("هوية", "Identity"),
        "totp" => ("رمز تحقق TOTP", "TOTP Code"),
        "locked" => ("الخزنة مقفلة", "Vault Locked"),
        "unlocked" => ("تم فتح الخزنة بنجاح", "Vault unlocked"),
        "wrong_password" => ("كلمة المرور غير صحيحة", "Wrong password"),
        "saved" => ("تم الحفظ", "Saved"),
        "deleted" => ("تم النقل إلى سلة المهملات", "Moved to trash"),
        "restore" => ("استعادة", "Restore"),
        "purge" => ("حذف نهائي", "Delete Permanently"),
        "copied" => ("تم النسخ — سيُمسح تلقائياً", "Copied — will auto-clear"),
        "synced" => ("اكتملت المزامنة", "Sync complete"),
        "sync_failed" => ("فشلت المزامنة", "Sync failed"),
        "strength" => ("قوة كلمة المرور", "Password strength"),
        "no_items" => (
            "لا عناصر هنا بعد — أنشئ أول عنصر",
            "No items yet — create your first",
        ),
        "type" => ("النوع", "Type"),
        "attach" => ("إرفاق ملف", "Attach File"),
        "language" => ("اللغة", "Language"),
        "auto_lock" => ("قفل تلقائي (دقيقة)", "Auto-lock (minutes)"),
        "clipboard_clear" => ("مسح الحافظة (ثانية)", "Clipboard clear (seconds)"),
        "providers" => ("خدمات المزامنة", "Sync Providers"),
        "add_provider_hint" => (
            "أضف JSONBin / Supabase / WebDAV / Git / REST من سطر الأوامر: provider add",
            "Add JSONBin / Supabase / WebDAV / Git / REST from CLI: provider add",
        ),
        "attachments" => ("المرفقات", "Attachments"),
        "generate_password" => ("توليد كلمة مرور جديدة", "Generate New Password"),
        "update_available" => ("يتوفر تحديث جديد", "Update Available"),
        "update_now" => ("تحديث الآن", "Update Now"),
        "update_later" => ("لاحقاً", "Later"),
        "update_checking" => ("جارٍ فحص التحديثات…", "Checking for updates…"),
        "update_up_to_date" => ("أنت على أحدث إصدار", "You are up to date"),
        "update_failed" => ("تعذّر فحص التحديثات", "Could not check for updates"),
        "update_downloading" => (
            "جارٍ تنزيل التحديث وتثبيته…",
            "Downloading and installing update…",
        ),
        "check_updates" => ("فحص التحديثات", "Check for Updates"),
        _ => (key, key),
    };
    match lang {
        Lang::Ar => ar,
        Lang::En => en,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_resolve() {
        assert_eq!(Lang::parse("ar-EG"), Some(Lang::Ar));
        assert_eq!(Lang::parse("en_US"), Some(Lang::En));
        assert_eq!(Lang::parse("fr"), None);
        assert_eq!(Lang::resolve("ar"), Lang::Ar);
        assert!(Lang::Ar.is_rtl());
        assert!(!Lang::En.is_rtl());
    }

    #[test]
    fn translations_exist() {
        for k in [
            "unlock",
            "search",
            "all_items",
            "save",
            "sync_now",
            "attachments",
            "generate_password",
            "update_available",
            "update_now",
            "check_updates",
            "restore",
            "purge",
        ] {
            assert_ne!(t(Lang::Ar, k), k);
            assert_ne!(t(Lang::En, k), k);
            assert_ne!(t(Lang::Ar, k), t(Lang::En, k));
        }
    }
}
