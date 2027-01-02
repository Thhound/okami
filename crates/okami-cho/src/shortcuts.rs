//! Catálogo, parser e gerador atômico de atalhos do Okami em `~/.config/hypr/okami_shortcuts.lua`.
//!
//! Preserva intactas quaisquer linhas escritas manualmente pelo usuário fora do bloco gerenciado
//! (`-- okami:shortcuts:begin` .. `-- okami:shortcuts:end`).

use std::fs;
use std::path::{Path, PathBuf};

use okami_core::atomic::write_atomic_str;

const BEGIN_MARK: &str = "-- okami:shortcuts:begin";
const END_MARK: &str = "-- okami:shortcuts:end";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutEntry {
    pub id: &'static str,
    pub category: &'static str,
    pub label: &'static str,
    pub default_combo: &'static str,
    pub combo: String,
    pub bin_name: &'static str,
    pub args: &'static str,
}

impl ShortcutEntry {
    pub fn is_default(&self) -> bool {
        self.combo.eq_ignore_ascii_case(self.default_combo)
    }

    pub fn is_disabled(&self) -> bool {
        self.combo.trim().is_empty()
    }
}

pub fn default_shortcuts() -> Vec<ShortcutEntry> {
    vec![
        ShortcutEntry {
            id: "fumi",
            category: "Aplicativos",
            label: "Anotações rápidas (Fumi)",
            default_combo: "SUPER + A",
            combo: "SUPER + A".into(),
            bin_name: "fumi",
            args: " --toggle",
        },
        ShortcutEntry {
            id: "cho",
            category: "Aplicativos",
            label: "Configurações (Cho)",
            default_combo: "SUPER + apostrophe",
            combo: "SUPER + apostrophe".into(),
            bin_name: "cho",
            args: " --toggle",
        },
        ShortcutEntry {
            id: "keyboard",
            category: "Acessibilidade",
            label: "Teclado virtual (ABNT2)",
            default_combo: "SUPER + SHIFT + K",
            combo: "SUPER + SHIFT + K".into(),
            bin_name: "cho",
            args: " --keyboard",
        },
        ShortcutEntry {
            id: "mado",
            category: "Aplicativos",
            label: "Lançador (Mado)",
            default_combo: "",
            combo: String::new(),
            bin_name: "mado",
            args: " --toggle",
        },
        ShortcutEntry {
            id: "clipboard",
            category: "Aplicativos",
            label: "Área de transferência (Mado)",
            default_combo: "",
            combo: String::new(),
            bin_name: "mado",
            args: " --toggle --clipboard",
        },
        ShortcutEntry {
            id: "power",
            category: "Sistema",
            label: "Menu de energia (Mado)",
            default_combo: "",
            combo: String::new(),
            bin_name: "mado",
            args: " --toggle --power",
        },
        ShortcutEntry {
            id: "volumes",
            category: "Áudio",
            label: "Popup de Volumes (Koma)",
            default_combo: "",
            combo: String::new(),
            bin_name: "koma",
            args: " --toggle --tab volumes",
        },
        ShortcutEntry {
            id: "suzu",
            category: "Sistema",
            label: "Central de notificações (Suzu)",
            default_combo: "",
            combo: String::new(),
            bin_name: "suzu",
            args: " --toggle",
        },
    ]
}

pub fn shortcuts_file_path() -> PathBuf {
    let cfg = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())).join(".config")
        });
    cfg.join("hypr").join("okami_shortcuts.lua")
}

/// Lê o arquivo `okami_shortcuts.lua` (se existir) e preenche as combinações atuais.
pub fn load_shortcuts_from(path: &Path) -> Vec<ShortcutEntry> {
    let mut entries = default_shortcuts();
    let Ok(raw) = fs::read_to_string(path) else {
        return entries;
    };

    let has_managed = raw.contains(BEGIN_MARK) && raw.contains(END_MARK);
    if has_managed {
        // Dentro do bloco gerenciado, só o que está listado fica ativo (ações omitidas foram desativadas)
        for e in &mut entries {
            e.combo.clear();
        }
    }

    for line in raw.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("hl.bind(") else {
            continue;
        };
        let Some((combo_raw, cmd_part)) = rest.split_once(',') else {
            continue;
        };
        let combo = combo_raw.trim().trim_matches('"').trim_matches('\'').trim();
        for e in &mut entries {
            let needle = format!("'{}' .. \"{}\"", e.bin_name, e.args);
            let needle_alt = format!("{}'{}", e.bin_name, e.args);
            let needle_direct = format!("{}\"{}", e.bin_name, e.args);
            if cmd_part.contains(&needle)
                || cmd_part.contains(&needle_alt)
                || cmd_part.contains(&needle_direct)
                || (cmd_part.contains(e.bin_name) && cmd_part.contains(e.args.trim()))
            {
                e.combo = combo.to_string();
                break;
            }
        }
    }

    entries
}

pub fn load_shortcuts() -> Vec<ShortcutEntry> {
    load_shortcuts_from(&shortcuts_file_path())
}

/// Detecta se `combo` já está atribuído a outra ação diferente de `self_id`.
pub fn find_conflict<'a>(
    entries: &'a [ShortcutEntry],
    self_id: &str,
    combo: &str,
) -> Option<&'a ShortcutEntry> {
    let norm = combo.trim().to_ascii_uppercase();
    if norm.is_empty() {
        return None;
    }
    entries
        .iter()
        .find(|e| e.id != self_id && e.combo.trim().to_ascii_uppercase() == norm)
}

/// Renderiza o bloco Lua gerenciado preservando linhas manuais fora do bloco.
pub fn render_shortcuts_lua(existing: &str, entries: &[ShortcutEntry]) -> String {
    let mut managed = String::new();
    managed.push_str(BEGIN_MARK);
    managed.push('\n');
    managed.push_str("local bin = os.getenv(\"HOME\") .. \"/.local/bin/\"\n");
    for e in entries {
        let combo = e.combo.trim();
        if combo.is_empty() {
            continue;
        }
        managed.push_str(&format!(
            "hl.bind(\"{combo}\", hl.dsp.exec_cmd('\"' .. bin .. '{}\"{}'))\n",
            e.bin_name, e.args
        ));
    }
    managed.push_str(END_MARK);
    managed.push('\n');

    if let (Some(start), Some(end_pos)) = (existing.find(BEGIN_MARK), existing.find(END_MARK)) {
        let after_end = existing[end_pos..]
            .find('\n')
            .map(|i| end_pos + i + 1)
            .unwrap_or(existing.len());
        let mut out = String::new();
        out.push_str(&existing[..start]);
        out.push_str(&managed);
        out.push_str(&existing[after_end..]);
        return out;
    }

    // Migração limpa de arquivo legado: preserva comentários/linhas manuais que não sejam os binds padrão migrados
    let mut preserved = String::new();
    for line in existing.lines() {
        let t = line.trim();
        if t.is_empty()
            || t == "-- Load once with require(\"okami_shortcuts\") from Hyprland."
            || t.starts_with("local bin = os.getenv(\"HOME\")")
            || (t.starts_with("hl.bind(")
                && (t.contains("fumi\" --toggle")
                    || t.contains("cho\" --toggle")
                    || t.contains("cho\" --keyboard")))
        {
            continue;
        }
        preserved.push_str(line);
        preserved.push('\n');
    }

    let mut out = String::from("-- Load once with require(\"okami_shortcuts\") from Hyprland.\n");
    out.push_str(&managed);
    if !preserved.is_empty() {
        out.push('\n');
        out.push_str(&preserved);
    }
    out
}

pub fn save_shortcuts_to(path: &Path, entries: &[ShortcutEntry]) -> Result<(), String> {
    let existing = fs::read_to_string(path).unwrap_or_default();
    let rendered = render_shortcuts_lua(&existing, entries);
    write_atomic_str(path, &rendered).map_err(|e| format!("Falha ao salvar atalhos: {e}"))
}

pub fn save_shortcuts_and_reload(entries: &[ShortcutEntry]) -> Result<(), String> {
    let path = shortcuts_file_path();
    save_shortcuts_to(&path, entries)?;
    let _ = okami_core::wm::default_backend().reload_config();
    Ok(())
}

/// Converte um `Keystroke` do GPUI para o formato `MOD + KEY` usado por `hl.bind(...)`.
pub fn keystroke_to_hypr_combo(ks: &gpui::Keystroke) -> Option<String> {
    let key = ks.key.trim();
    if key.is_empty()
        || matches!(
            key,
            "control" | "shift" | "alt" | "platform" | "super" | "meta" | "capslock"
        )
    {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    if ks.modifiers.platform {
        parts.push("SUPER".into());
    }
    if ks.modifiers.control {
        parts.push("CTRL".into());
    }
    if ks.modifiers.alt {
        parts.push("ALT".into());
    }
    if ks.modifiers.shift {
        parts.push("SHIFT".into());
    }
    if parts.is_empty() {
        // Exige ao menos um modificador para não sequestrar teclas comuns de digitação
        return None;
    }
    let mapped_key = match key {
        " " | "space" => "Space".into(),
        "'" => "apostrophe".into(),
        "escape" => "Escape".into(),
        "enter" | "return" => "Return".into(),
        "tab" => "Tab".into(),
        "backspace" => "BackSpace".into(),
        "delete" => "Delete".into(),
        k if k.len() == 1 => k.to_ascii_uppercase(),
        k => {
            let mut chs = k.chars();
            match chs.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chs.as_str()),
                None => return None,
            }
        }
    };
    parts.push(mapped_key);
    Some(parts.join(" + "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_roundtrip_preserves_manual_lines_and_keyboard_bind() {
        let dir = std::env::temp_dir().join(format!("okami-shortcuts-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("okami_shortcuts.lua");
        fs::write(
            &path,
            "-- Linha manual do usuario\nhl.bind(\"SUPER + W\", hl.dsp.exec_cmd(\"firefox\"))\n",
        )
        .unwrap();

        let mut list = default_shortcuts();
        assert!(
            list.iter()
                .any(|e| e.id == "keyboard" && e.combo == "SUPER + SHIFT + K" && e.args.contains("--keyboard"))
        );
        list.iter_mut()
            .find(|e| e.id == "fumi")
            .unwrap()
            .combo = "SUPER + ALT + N".into();

        save_shortcuts_to(&path, &list).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("-- Linha manual do usuario"));
        assert!(saved.contains("firefox"));
        assert!(saved.contains("cho\" --keyboard"));

        let reloaded = load_shortcuts_from(&path);
        assert_eq!(
            reloaded.iter().find(|e| e.id == "fumi").unwrap().combo,
            "SUPER + ALT + N"
        );
        assert_eq!(
            reloaded.iter().find(|e| e.id == "keyboard").unwrap().combo,
            "SUPER + SHIFT + K"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn conflict_detection_catches_duplicate_combos_case_insensitive() {
        let list = default_shortcuts();
        let c = find_conflict(&list, "cho", "super + a");
        assert_eq!(c.map(|e| e.id), Some("fumi"));
        assert!(find_conflict(&list, "fumi", "SUPER + A").is_none());
        assert!(find_conflict(&list, "mado", "").is_none());
    }
}
