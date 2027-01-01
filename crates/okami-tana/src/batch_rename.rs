use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchRenameMode {
    Replace,
    Numbering,
}

#[derive(Clone, Debug)]
pub struct BatchRenameForm {
    pub pane: usize,
    pub sources: Vec<PathBuf>,
    pub mode: BatchRenameMode,
    pub find: String,
    pub replace: String,
    pub case_sensitive: bool,
    pub pattern: String,
    pub start_number: String,
    pub step: String,
    pub padding: String,
    pub preserve_ext: bool,
    pub active_field: usize,
    pub cursor_pos: usize,
}

impl BatchRenameForm {
    pub fn new(pane: usize, sources: Vec<PathBuf>) -> Self {
        Self {
            pane,
            sources,
            mode: BatchRenameMode::Replace,
            find: String::new(),
            replace: String::new(),
            case_sensitive: false,
            pattern: "{name}_{n}".to_string(),
            start_number: "1".to_string(),
            step: "1".to_string(),
            padding: "2".to_string(),
            preserve_ext: true,
            active_field: 0,
            cursor_pos: 0,
        }
    }

    pub fn field_count(&self) -> usize {
        match self.mode {
            BatchRenameMode::Replace => 2,
            BatchRenameMode::Numbering => 4,
        }
    }

    pub fn set_mode(&mut self, mode: BatchRenameMode) {
        if self.mode != mode {
            self.mode = mode;
            self.active_field = 0;
            self.cursor_pos = self.active_str().chars().count();
        }
    }

    pub fn set_active_field(&mut self, idx: usize) {
        let count = self.field_count();
        self.active_field = idx.min(count.saturating_sub(1));
        self.cursor_pos = self.active_str().chars().count();
    }

    pub fn next_field(&mut self) {
        let count = self.field_count();
        self.active_field = (self.active_field + 1) % count;
        self.cursor_pos = self.active_str().chars().count();
    }

    pub fn prev_field(&mut self) {
        let count = self.field_count();
        self.active_field = (self.active_field + count - 1) % count;
        self.cursor_pos = self.active_str().chars().count();
    }

    pub fn active_is_numeric(&self) -> bool {
        self.mode == BatchRenameMode::Numbering && self.active_field >= 1
    }

    pub fn active_str(&self) -> &str {
        match self.mode {
            BatchRenameMode::Replace => match self.active_field {
                0 => &self.find,
                _ => &self.replace,
            },
            BatchRenameMode::Numbering => match self.active_field {
                0 => &self.pattern,
                1 => &self.start_number,
                2 => &self.step,
                _ => &self.padding,
            },
        }
    }

    pub fn active_mut(&mut self) -> &mut String {
        match self.mode {
            BatchRenameMode::Replace => match self.active_field {
                0 => &mut self.find,
                _ => &mut self.replace,
            },
            BatchRenameMode::Numbering => match self.active_field {
                0 => &mut self.pattern,
                1 => &mut self.start_number,
                2 => &mut self.step,
                _ => &mut self.padding,
            },
        }
    }

    fn byte_index_at(text: &str, char_idx: usize) -> usize {
        if char_idx == 0 {
            return 0;
        }
        text.char_indices()
            .nth(char_idx)
            .map(|(byte_idx, _)| byte_idx)
            .unwrap_or(text.len())
    }

    pub fn push_str(&mut self, s: &str) {
        let to_insert: String = if self.active_is_numeric() {
            s.chars().filter(|c| c.is_ascii_digit()).collect()
        } else {
            s.to_string()
        };
        if to_insert.is_empty() {
            return;
        }
        let added_chars = to_insert.chars().count();
        let mut pos = self.cursor_pos;
        let field = self.active_mut();
        let len = field.chars().count();
        if pos > len {
            pos = len;
        }
        let byte_idx = Self::byte_index_at(field, pos);
        field.insert_str(byte_idx, &to_insert);
        self.cursor_pos = pos + added_chars;
    }

    pub fn pop_char(&mut self, clear_all: bool) {
        if clear_all {
            self.active_mut().clear();
            self.cursor_pos = 0;
            return;
        }
        let mut pos = self.cursor_pos;
        let field = self.active_mut();
        let len = field.chars().count();
        if pos > len {
            pos = len;
        }
        if pos == 0 {
            self.cursor_pos = 0;
            return;
        }
        let start = Self::byte_index_at(field, pos - 1);
        let end = Self::byte_index_at(field, pos);
        field.drain(start..end);
        self.cursor_pos = pos - 1;
    }

    pub fn delete_char(&mut self) {
        let mut pos = self.cursor_pos;
        let field = self.active_mut();
        let len = field.chars().count();
        if pos > len {
            pos = len;
        }
        if pos < len {
            let start = Self::byte_index_at(field, pos);
            let end = Self::byte_index_at(field, pos + 1);
            field.drain(start..end);
        }
        self.cursor_pos = pos;
    }

    pub fn move_left(&mut self) {
        let len = self.active_str().chars().count();
        self.cursor_pos = self.cursor_pos.min(len).saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        let len = self.active_str().chars().count();
        let pos = self.cursor_pos.min(len);
        self.cursor_pos = if pos < len { pos + 1 } else { len };
    }

    pub fn move_home(&mut self) {
        self.cursor_pos = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor_pos = self.active_str().chars().count();
    }

    pub fn move_word_left(&mut self) {
        let chars: Vec<char> = self.active_str().chars().collect();
        let mut pos = self.cursor_pos.min(chars.len());
        while pos > 0 && !chars[pos - 1].is_alphanumeric() {
            pos -= 1;
        }
        while pos > 0 && chars[pos - 1].is_alphanumeric() {
            pos -= 1;
        }
        self.cursor_pos = pos;
    }

    pub fn move_word_right(&mut self) {
        let chars: Vec<char> = self.active_str().chars().collect();
        let len = chars.len();
        let mut pos = self.cursor_pos.min(len);
        while pos < len && !chars[pos].is_alphanumeric() {
            pos += 1;
        }
        while pos < len && chars[pos].is_alphanumeric() {
            pos += 1;
        }
        self.cursor_pos = pos;
    }

    pub fn render_active_with_caret(&self) -> String {
        let text = self.active_str();
        let len = text.chars().count();
        let byte_idx = Self::byte_index_at(text, self.cursor_pos.min(len));
        let mut out = String::with_capacity(text.len() + "▏".len());
        out.push_str(&text[..byte_idx]);
        out.push('▏');
        out.push_str(&text[byte_idx..]);
        out
    }

    pub fn build_plan(&self) -> BatchRenamePlan {
        let start = self.start_number.trim().parse::<usize>().unwrap_or(1);
        let step = self.step.trim().parse::<usize>().unwrap_or(1).max(1);
        let pad = self.padding.trim().parse::<usize>().unwrap_or(0).min(12);
        let has_ext_token = self.pattern.contains("{ext}");

        let mut entries = Vec::with_capacity(self.sources.len());
        for (idx, src) in self.sources.iter().enumerate() {
            let old_name = src
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let is_dir = fs::symlink_metadata(src)
                .map(|m| m.is_dir())
                .unwrap_or(false);

            let new_name = match self.mode {
                BatchRenameMode::Replace => {
                    if self.find.is_empty() {
                        old_name.clone()
                    } else if self.preserve_ext {
                        let (stem, ext) = split_stem_ext(&old_name, is_dir);
                        let replaced =
                            replace_text(stem, &self.find, &self.replace, self.case_sensitive);
                        format!("{replaced}{ext}")
                    } else {
                        replace_text(&old_name, &self.find, &self.replace, self.case_sensitive)
                    }
                }
                BatchRenameMode::Numbering => {
                    let (stem, ext) = split_stem_ext(&old_name, is_dir);
                    let num = start.saturating_add(idx.saturating_mul(step));
                    let num_str = if pad > 1 {
                        format!("{num:0>width$}", width = pad)
                    } else {
                        num.to_string()
                    };
                    let mut rendered = expand_pattern(&self.pattern, stem, ext, &num_str);
                    if !has_ext_token && self.preserve_ext {
                        rendered.push_str(ext);
                    }
                    rendered
                }
            };

            let dst = src
                .parent()
                .map(|p| p.join(&new_name))
                .unwrap_or_else(|| PathBuf::from(&new_name));
            let changed = dst != *src;
            let conflict = validate_new_name(&new_name)
                .err()
                .map(ConflictKind::InvalidName);

            entries.push(BatchRenameEntry {
                src: src.clone(),
                dst,
                old_name,
                new_name,
                changed,
                conflict,
            });
        }

        let moving_sources: HashSet<PathBuf> = entries
            .iter()
            .filter(|e| e.changed && e.conflict.is_none())
            .map(|e| e.src.clone())
            .collect();

        let mut dst_counts: HashMap<PathBuf, usize> = HashMap::with_capacity(entries.len());
        for entry in &entries {
            if entry.conflict.is_none() {
                *dst_counts.entry(entry.dst.clone()).or_insert(0) += 1;
            }
        }

        for entry in &mut entries {
            if entry.conflict.is_some() {
                continue;
            }
            if dst_counts.get(&entry.dst).copied().unwrap_or(0) > 1 {
                entry.conflict = Some(ConflictKind::DuplicateTarget);
                continue;
            }
            if entry.changed {
                if has_renamed_ancestor(&entry.src, &moving_sources) {
                    entry.conflict = Some(ConflictKind::NestedInsideRenamedDir);
                    continue;
                }
                if !moving_sources.contains(&entry.dst) && fs::symlink_metadata(&entry.dst).is_ok()
                {
                    entry.conflict = Some(ConflictKind::AlreadyExists);
                }
            }
        }

        BatchRenamePlan { entries }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConflictKind {
    InvalidName(String),
    DuplicateTarget,
    AlreadyExists,
    NestedInsideRenamedDir,
}

impl ConflictKind {
    pub fn label(&self) -> String {
        match self {
            ConflictKind::InvalidName(msg) => msg.clone(),
            ConflictKind::DuplicateTarget => "Colisão no lote".to_string(),
            ConflictKind::AlreadyExists => "Já existe no disco".to_string(),
            ConflictKind::NestedInsideRenamedDir => "Dentro de pasta renomeada".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchRenameEntry {
    pub src: PathBuf,
    pub dst: PathBuf,
    pub old_name: String,
    pub new_name: String,
    pub changed: bool,
    pub conflict: Option<ConflictKind>,
}

#[derive(Clone, Debug)]
pub struct BatchRenamePlan {
    pub entries: Vec<BatchRenameEntry>,
}

impl BatchRenamePlan {
    pub fn changed_count(&self) -> usize {
        self.entries.iter().filter(|e| e.changed).count()
    }

    pub fn conflict_count(&self) -> usize {
        self.entries.iter().filter(|e| e.conflict.is_some()).count()
    }

    pub fn has_conflicts(&self) -> bool {
        self.entries.iter().any(|e| e.conflict.is_some())
    }

    pub fn can_apply(&self) -> bool {
        !self.has_conflicts() && self.changed_count() > 0
    }
}

pub fn split_stem_ext(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(idx) if idx > 0 && idx < name.len() - 1 => (&name[..idx], &name[idx..]),
        _ => (name, ""),
    }
}

fn validate_new_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Nome vazio".to_string());
    }
    if name == "." || name == ".." {
        return Err("Nome reservado".to_string());
    }
    if name.contains('/') || name.contains('\0') {
        return Err("Caractere inválido".to_string());
    }
    Ok(())
}

fn replace_text(haystack: &str, needle: &str, replacement: &str, case_sensitive: bool) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    if case_sensitive {
        return haystack.replace(needle, replacement);
    }
    let needle_chars: Vec<String> = needle
        .chars()
        .map(|c| c.to_lowercase().to_string())
        .collect();
    let n_len = needle_chars.len();
    let h_chars: Vec<char> = haystack.chars().collect();
    let h_lower: Vec<String> = h_chars
        .iter()
        .map(|c| c.to_lowercase().to_string())
        .collect();

    let mut out = String::with_capacity(haystack.len());
    let mut i = 0;
    while i < h_chars.len() {
        if i + n_len <= h_chars.len() && h_lower[i..i + n_len] == needle_chars[..] {
            out.push_str(replacement);
            i += n_len;
        } else {
            out.push(h_chars[i]);
            i += 1;
        }
    }
    out
}

fn expand_pattern(pattern: &str, stem: &str, ext: &str, num: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + stem.len() + ext.len() + num.len());
    let mut rest = pattern;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("{name}") {
            out.push_str(stem);
            rest = after;
        } else if let Some(after) = rest.strip_prefix("{n}") {
            out.push_str(num);
            rest = after;
        } else if let Some(after) = rest.strip_prefix("{ext}") {
            out.push_str(ext);
            rest = after;
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}

fn has_renamed_ancestor(path: &Path, moving_sources: &HashSet<PathBuf>) -> bool {
    let mut cur = path.parent();
    while let Some(ancestor) = cur {
        if moving_sources.contains(ancestor) {
            return true;
        }
        cur = ancestor.parent();
    }
    false
}

/// Executes a validated batch rename plan using a two-phase atomic rename (`RENAME_NOREPLACE`)
/// so chains (`1 -> 2, 2 -> 3`) and swaps (`a <-> b`) succeed without overwriting.
/// Returns the list of `(old_path, new_path)` pairs actually renamed.
pub fn execute_batch_rename(plan: &BatchRenamePlan) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    if plan.has_conflicts() {
        return Err(format!(
            "Resolva {} conflito(s) antes de renomear",
            plan.conflict_count()
        ));
    }

    let pairs: Vec<(PathBuf, PathBuf)> = plan
        .entries
        .iter()
        .filter(|e| e.changed)
        .map(|e| (e.src.clone(), e.dst.clone()))
        .collect();

    if pairs.is_empty() {
        return Ok(Vec::new());
    }

    execute_two_phase_renames(&pairs)?;
    Ok(pairs)
}

/// Returns true when a set of `(from, to)` pairs stays within the same parent directories
/// (i.e. a batch rename) so undo should use atomic two-phase rename to handle chains and swaps.
pub fn is_same_dir_rename_batch(pairs: &[(PathBuf, PathBuf)]) -> bool {
    !pairs.is_empty() && pairs.iter().all(|(src, dst)| src.parent() == dst.parent())
}

/// Reverts a batch rename (`(old_path, new_path)` pairs) atomically without overwriting
/// any file created in the meantime.
pub fn undo_batch_rename(pairs: &[(PathBuf, PathBuf)]) -> Result<usize, String> {
    if pairs.is_empty() {
        return Ok(0);
    }

    let rev_pairs: Vec<(PathBuf, PathBuf)> = pairs
        .iter()
        .map(|(old_path, new_path)| (new_path.clone(), old_path.clone()))
        .collect();

    let moving_sources: HashSet<&PathBuf> = rev_pairs.iter().map(|(src, _)| src).collect();
    let mut seen_dsts: HashSet<&PathBuf> = HashSet::with_capacity(rev_pairs.len());

    for (src, dst) in &rev_pairs {
        if fs::symlink_metadata(src).is_err() {
            return Err(format!(
                "Item não encontrado para desfazer: {}",
                src.display()
            ));
        }
        if !seen_dsts.insert(dst) {
            return Err(format!("Destino duplicado ao desfazer: {}", dst.display()));
        }
        if !moving_sources.contains(dst) && fs::symlink_metadata(dst).is_ok() {
            return Err(format!(
                "Já existe um item no caminho original: {}",
                dst.display()
            ));
        }
    }

    execute_two_phase_renames(&rev_pairs)?;
    Ok(rev_pairs.len())
}

fn rollback(staged: &[(&Path, PathBuf, &Path)], committed: usize, mut error: String) -> String {
    let mut stranded = std::collections::HashSet::new();
    for (index, (original, tmp, dst)) in staged[..committed].iter().enumerate().rev() {
        if let Err(e) = rename_no_replace(dst, tmp) {
            stranded.insert(index);
            error.push_str(&format!(
                "\nReversão incompleta: {} → {} ({e})",
                dst.display(),
                original.display()
            ));
        }
    }
    for (index, (original, tmp, _)) in staged.iter().enumerate().rev() {
        if stranded.contains(&index) {
            continue;
        }
        if let Err(e) = rename_no_replace(tmp, original) {
            error.push_str(&format!(
                "\nReversão incompleta: {} → {} ({e})",
                tmp.display(),
                original.display()
            ));
        }
    }
    error
}

#[test]
fn rollback_reports_stranded_destination_without_moving_foreign_temp() {
    let root = std::env::temp_dir().join(format!("tana-test-rollback-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let src = root.join("src");
    let tmp = root.join("tmp");
    let dst = root.join("dst");
    std::fs::write(&tmp, b"foreign").unwrap();
    std::fs::write(&dst, b"original").unwrap();
    let message = rollback(&[(&src, tmp.clone(), &dst)], 1, "falha".into());
    assert!(message.contains("Reversão incompleta"));
    assert!(!src.exists());
    assert_eq!(std::fs::read(tmp).unwrap(), b"foreign");
    assert_eq!(std::fs::read(dst).unwrap(), b"original");
    std::fs::remove_dir_all(root).unwrap();
}

fn execute_two_phase_renames(pairs: &[(PathBuf, PathBuf)]) -> Result<(), String> {
    let mut staged: Vec<(&Path, PathBuf, &Path)> = Vec::with_capacity(pairs.len());

    // Phase 1: move every source to a unique temporary sibling path.
    for (src, dst) in pairs {
        match stage_to_temp(src) {
            Ok(tmp) => staged.push((src.as_path(), tmp, dst.as_path())),
            Err(err) => {
                return Err(rollback(&staged, 0, err));
            }
        }
    }

    // Phase 2: move every temporary path to its final destination.
    let mut committed = 0usize;
    for (idx, (_, tmp, dst)) in staged.iter().enumerate() {
        match rename_no_replace(tmp, dst) {
            Ok(()) => committed = idx + 1,
            Err(e) => {
                return Err(rollback(
                    &staged,
                    committed,
                    format!("Erro ao renomear para {}: {e}", dst.display()),
                ));
            }
        }
    }

    Ok(())
}

fn stage_to_temp(src: &Path) -> Result<PathBuf, String> {
    static NEXT_TMP: AtomicU64 = AtomicU64::new(0);
    let Some(parent) = src.parent() else {
        return Err("Não é possível renomear a raiz".to_string());
    };
    let pid = std::process::id();
    for _ in 0..1024 {
        let seq = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".tana-batch-{pid}-{seq}"));
        match rename_no_replace(src, &candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Erro ao preparar {}: {e}", src.display())),
        }
    }
    Err(format!(
        "Não foi possível alocar nome temporário para {}",
        src.display()
    ))
}

fn rename_no_replace(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let from = CString::new(src.as_os_str().as_bytes())?;
    let to = CString::new(dst.as_os_str().as_bytes())?;
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}
