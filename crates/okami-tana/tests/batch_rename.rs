#![allow(dead_code)]
#[path = "../src/batch_rename.rs"]
mod batch_rename;

use batch_rename::{
    BatchRenameEntry, BatchRenameForm, BatchRenameMode, BatchRenamePlan, ConflictKind,
    execute_batch_rename, is_same_dir_rename_batch, split_stem_ext, undo_batch_rename,
};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, fs};

struct Sandbox(PathBuf);

impl Sandbox {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "tana-batch-rename-test-{}-{id}-{tag}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, content: &str) -> PathBuf {
        let p = self.0.join(name);
        fs::write(&p, content).unwrap();
        p
    }

    fn dir(&self, name: &str) -> PathBuf {
        let p = self.0.join(name);
        fs::create_dir(&p).unwrap();
        p
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn split_stem_ext_handles_files_dotfiles_and_dirs() {
    assert_eq!(split_stem_ext("photo.jpg", false), ("photo", ".jpg"));
    assert_eq!(split_stem_ext("archive.tar.gz", false), ("archive.tar", ".gz"));
    assert_eq!(split_stem_ext(".bashrc", false), (".bashrc", ""));
    assert_eq!(split_stem_ext(".env.local", false), (".env", ".local"));
    assert_eq!(split_stem_ext("README", false), ("README", ""));
    assert_eq!(split_stem_ext("v1.2.3", true), ("v1.2.3", ""));
}

#[test]
fn replace_mode_preserves_extension_and_case_options() {
    let sb = Sandbox::new("replace");
    let f1 = sb.file("IMG_001.jpg", "1");
    let f2 = sb.file("img_002.jpg", "2");
    let f3 = sb.file("notes.txt", "3");
    let d1 = sb.dir("IMG.v1");

    let mut form = BatchRenameForm::new(0, vec![f1.clone(), f2.clone(), f3.clone(), d1.clone()]);
    form.mode = BatchRenameMode::Replace;
    form.find = "img".to_string();
    form.replace = "foto".to_string();
    form.case_sensitive = false;
    form.preserve_ext = true;

    let plan = form.build_plan();
    assert!(!plan.has_conflicts());
    assert_eq!(plan.changed_count(), 3);
    assert_eq!(plan.entries[0].new_name, "foto_001.jpg");
    assert_eq!(plan.entries[1].new_name, "foto_002.jpg");
    assert_eq!(plan.entries[2].new_name, "notes.txt");
    assert!(!plan.entries[2].changed);
    assert_eq!(plan.entries[3].new_name, "foto.v1");

    form.case_sensitive = true;
    let plan_cs = form.build_plan();
    assert_eq!(plan_cs.changed_count(), 1);
    assert_eq!(plan_cs.entries[0].new_name, "IMG_001.jpg");
    assert_eq!(plan_cs.entries[1].new_name, "foto_002.jpg");

    form.case_sensitive = false;
    form.preserve_ext = false;
    form.find = ".jpg".to_string();
    form.replace = ".png".to_string();
    let plan_ext = form.build_plan();
    assert_eq!(plan_ext.entries[0].new_name, "IMG_001.png");
    assert_eq!(plan_ext.entries[1].new_name, "img_002.png");
}

#[test]
fn numbering_mode_supports_start_step_padding_and_single_pass_tokens() {
    let sb = Sandbox::new("numbering");
    let f1 = sb.file("alpha.png", "a");
    let f2 = sb.file("literal_{n}.png", "b");
    let f3 = sb.file("gamma", "c");

    let mut form = BatchRenameForm::new(0, vec![f1, f2, f3]);
    form.set_mode(BatchRenameMode::Numbering);
    form.pattern = "cap_{n}_{name}".to_string();
    form.start_number = "10".to_string();
    form.step = "5".to_string();
    form.padding = "3".to_string();
    form.preserve_ext = true;

    let plan = form.build_plan();
    assert!(plan.can_apply());
    assert_eq!(plan.entries[0].new_name, "cap_010_alpha.png");
    assert_eq!(plan.entries[1].new_name, "cap_015_literal_{n}.png");
    assert_eq!(plan.entries[2].new_name, "cap_020_gamma");

    form.pattern = "item_{n}{ext}".to_string();
    let plan_explicit_ext = form.build_plan();
    assert_eq!(plan_explicit_ext.entries[0].new_name, "item_010.png");
    assert_eq!(plan_explicit_ext.entries[2].new_name, "item_020");
}

#[test]
fn collision_detection_catches_duplicates_existing_files_symlinks_invalid_and_nested() {
    let sb = Sandbox::new("collisions");
    let f1 = sb.file("a_1.txt", "1");
    let f2 = sb.file("b_1.txt", "2");
    let existing = sb.file("taken.txt", "keep");
    let broken_link = sb.0.join("broken.txt");
    symlink(sb.0.join("missing_target"), &broken_link).unwrap();

    // 1. Duplicate target within the batch
    let mut dup_form = BatchRenameForm::new(0, vec![f1.clone(), f2.clone()]);
    dup_form.set_mode(BatchRenameMode::Numbering);
    dup_form.pattern = "same".to_string();
    let dup_plan = dup_form.build_plan();
    assert!(dup_plan.has_conflicts());
    assert_eq!(dup_plan.conflict_count(), 2);
    assert_eq!(dup_plan.entries[0].conflict, Some(ConflictKind::DuplicateTarget));
    assert_eq!(dup_plan.entries[1].conflict, Some(ConflictKind::DuplicateTarget));
    assert!(execute_batch_rename(&dup_plan).is_err());

    // 2. Collision with existing file and broken symlink on disk
    let mut disk_form = BatchRenameForm::new(0, vec![f1.clone(), f2.clone()]);
    disk_form.mode = BatchRenameMode::Replace;
    disk_form.find = "a_1".to_string();
    disk_form.replace = "taken".to_string();
    let disk_plan = disk_form.build_plan();
    assert_eq!(disk_plan.entries[0].conflict, Some(ConflictKind::AlreadyExists));
    assert_eq!(disk_plan.entries[1].conflict, None);
    assert!(existing.is_file());

    let mut link_form = BatchRenameForm::new(0, vec![f1.clone()]);
    link_form.mode = BatchRenameMode::Replace;
    link_form.find = "a_1".to_string();
    link_form.replace = "broken".to_string();
    let link_plan = link_form.build_plan();
    assert_eq!(link_plan.entries[0].conflict, Some(ConflictKind::AlreadyExists));

    // 3. Invalid characters / reserved names
    let mut invalid_form = BatchRenameForm::new(0, vec![f1.clone()]);
    invalid_form.set_mode(BatchRenameMode::Numbering);
    invalid_form.pattern = "sub/name".to_string();
    let invalid_plan = invalid_form.build_plan();
    assert!(matches!(
        invalid_plan.entries[0].conflict,
        Some(ConflictKind::InvalidName(_))
    ));

    // 4. Nested item inside a renamed directory
    let parent_dir = sb.dir("folder_old");
    let child_file = parent_dir.join("child_old.txt");
    fs::write(&child_file, "x").unwrap();
    let mut nested_form = BatchRenameForm::new(0, vec![parent_dir, child_file]);
    nested_form.mode = BatchRenameMode::Replace;
    nested_form.find = "old".to_string();
    nested_form.replace = "new".to_string();
    let nested_plan = nested_form.build_plan();
    assert_eq!(nested_plan.entries[0].conflict, None);
    assert_eq!(
        nested_plan.entries[1].conflict,
        Some(ConflictKind::NestedInsideRenamedDir)
    );
}

#[test]
fn chain_and_swap_renames_execute_and_undo_atomically() {
    let sb = Sandbox::new("chain-swap");
    let p1 = sb.file("1.txt", "one");
    let p2 = sb.file("2.txt", "two");
    let p3 = sb.file("3.txt", "three");

    // Chain: 1.txt -> 2.txt, 2.txt -> 3.txt, 3.txt -> 4.txt
    let mut form = BatchRenameForm::new(0, vec![p1.clone(), p2.clone(), p3.clone()]);
    form.set_mode(BatchRenameMode::Numbering);
    form.pattern = "{n}".to_string();
    form.start_number = "2".to_string();
    form.step = "1".to_string();
    form.padding = "1".to_string();
    form.preserve_ext = true;

    let plan = form.build_plan();
    assert!(plan.can_apply());
    let applied = execute_batch_rename(&plan).unwrap();
    assert_eq!(applied.len(), 3);
    assert!(is_same_dir_rename_batch(&applied));

    let p4 = sb.0.join("4.txt");
    assert!(!p1.exists());
    assert_eq!(fs::read_to_string(&p2).unwrap(), "one");
    assert_eq!(fs::read_to_string(&p3).unwrap(), "two");
    assert_eq!(fs::read_to_string(&p4).unwrap(), "three");

    // Undo chain
    let undone = undo_batch_rename(&applied).unwrap();
    assert_eq!(undone, 3);
    assert!(!p4.exists());
    assert_eq!(fs::read_to_string(&p1).unwrap(), "one");
    assert_eq!(fs::read_to_string(&p2).unwrap(), "two");
    assert_eq!(fs::read_to_string(&p3).unwrap(), "three");

    // Swap cycle: a.txt <-> b.txt
    let a = sb.file("a.txt", "alpha");
    let b = sb.file("b.txt", "beta");
    let swap_plan = BatchRenamePlan {
        entries: vec![
            BatchRenameEntry {
                src: a.clone(),
                dst: b.clone(),
                old_name: "a.txt".into(),
                new_name: "b.txt".into(),
                changed: true,
                conflict: None,
            },
            BatchRenameEntry {
                src: b.clone(),
                dst: a.clone(),
                old_name: "b.txt".into(),
                new_name: "a.txt".into(),
                changed: true,
                conflict: None,
            },
        ],
    };
    let swapped = execute_batch_rename(&swap_plan).unwrap();
    assert_eq!(fs::read_to_string(&a).unwrap(), "beta");
    assert_eq!(fs::read_to_string(&b).unwrap(), "alpha");

    undo_batch_rename(&swapped).unwrap();
    assert_eq!(fs::read_to_string(&a).unwrap(), "alpha");
    assert_eq!(fs::read_to_string(&b).unwrap(), "beta");
}

#[test]
fn undo_blocks_overwrite_and_phase2_race_rolls_back_cleanly() {
    let sb = Sandbox::new("rollback");
    let a = sb.file("a.txt", "alpha");
    let b = sb.file("b.txt", "beta");

    let mut form = BatchRenameForm::new(0, vec![a.clone(), b.clone()]);
    form.set_mode(BatchRenameMode::Numbering);
    form.pattern = "out_{n}".to_string();
    form.start_number = "1".to_string();
    form.padding = "1".to_string();

    let plan = form.build_plan();
    assert!(plan.can_apply());

    // Simulate an external race creating out_2.txt after planning but before execution
    let blocker = sb.file("out_2.txt", "external");
    assert!(execute_batch_rename(&plan).is_err());

    // External file untouched, original files rolled back, no temp files left behind
    assert_eq!(fs::read_to_string(&blocker).unwrap(), "external");
    assert_eq!(fs::read_to_string(&a).unwrap(), "alpha");
    assert_eq!(fs::read_to_string(&b).unwrap(), "beta");
    let leftovers: Vec<String> = fs::read_dir(&sb.0)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".tana-batch-"))
        .collect();
    assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");

    // Now remove blocker, execute cleanly, create a conflicting file at original path, and verify undo refuses to overwrite
    fs::remove_file(&blocker).unwrap();
    let applied = execute_batch_rename(&plan).unwrap();
    let out1 = sb.0.join("out_1.txt");
    let out2 = sb.0.join("out_2.txt");
    assert_eq!(fs::read_to_string(&out1).unwrap(), "alpha");
    assert_eq!(fs::read_to_string(&out2).unwrap(), "beta");

    let newcomer = sb.file("a.txt", "newcomer");
    assert!(undo_batch_rename(&applied).is_err());
    assert_eq!(fs::read_to_string(&newcomer).unwrap(), "newcomer");
    assert_eq!(fs::read_to_string(&out1).unwrap(), "alpha");
    assert_eq!(fs::read_to_string(&out2).unwrap(), "beta");

    // Remove newcomer and undo succeeds
    fs::remove_file(&newcomer).unwrap();
    assert_eq!(undo_batch_rename(&applied).unwrap(), 2);
    assert_eq!(fs::read_to_string(Path::new(&a)).unwrap(), "alpha");
    assert_eq!(fs::read_to_string(Path::new(&b)).unwrap(), "beta");
}

#[test]
fn batch_rename_form_cursor_navigation_editing_and_utf8() {
    let mut form = BatchRenameForm::new(0, vec![]);
    form.push_str("ação_2026");
    assert_eq!(form.find, "ação_2026");
    assert_eq!(form.render_active_with_caret(), "ação_2026▏");

    form.move_word_left();
    assert_eq!(form.render_active_with_caret(), "ação_▏2026");
    form.push_str("férias_");
    assert_eq!(form.find, "ação_férias_2026");
    assert_eq!(form.render_active_with_caret(), "ação_férias_▏2026");

    form.move_left();
    form.delete_char(); // deletes '_'
    assert_eq!(form.find, "ação_férias2026");
    form.pop_char(false); // deletes 's'
    assert_eq!(form.find, "ação_féria2026");

    form.move_home();
    assert_eq!(form.render_active_with_caret(), "▏ação_féria2026");
    form.move_word_right();
    assert_eq!(form.render_active_with_caret(), "ação▏_féria2026");
    form.move_end();
    assert_eq!(form.render_active_with_caret(), "ação_féria2026▏");

    // Numeric field in Numbering mode respects cursor and filters non-digits
    form.set_mode(BatchRenameMode::Numbering);
    form.set_active_field(1); // start_number = "1"
    assert_eq!(form.render_active_with_caret(), "1▏");
    form.move_home();
    form.push_str("a2b");
    assert_eq!(form.start_number, "21");
    assert_eq!(form.render_active_with_caret(), "2▏1");
}
