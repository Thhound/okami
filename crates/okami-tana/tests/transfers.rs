//! Linux filesystem regressions. The trash test runs in a subprocess with a disposable HOME.
#![allow(dead_code)]
#[path = "../src/fs_ops.rs"]
mod ops;
use std::{
    env, fs,
    os::unix::fs::{MetadataExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

struct Sandbox(PathBuf);
impl Sandbox {
    fn new(root: &Path, tag: &str) -> Self {
        let path = root.join(format!("tana-test-{}-{tag}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn trash_failure_keeps_restore_information() {
    if env::var_os("TANA_SANDBOX").is_none() {
        let home = Sandbox::new(&env::temp_dir(), "trash");
        let status = Command::new(env::current_exe().unwrap())
            .env("HOME", &home.0)
            .env("TANA_SANDBOX", &home.0)
            .args(["--exact", "trash_failure_keeps_restore_information"])
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let home = PathBuf::from(env::var_os("TANA_SANDBOX").unwrap());
    assert_eq!(home, PathBuf::from(env::var_os("HOME").unwrap()));
    assert!(
        home.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("tana-test-")
    );
    assert!(fs::read_dir(&home).unwrap().next().is_none());
    let original = home.join("item");
    fs::write(&original, b"test").unwrap();
    let names = ops::move_to_trash_tracked(std::slice::from_ref(&original)).unwrap();
    let files = ops::trash_root().join("files");
    let info = ops::trash_root().join("info/item.trashinfo");
    // A regular file in place of the item directory fails even with root privileges.
    let saved = home.join("saved");
    fs::rename(&files, &saved).unwrap();
    fs::write(&files, b"unavailable").unwrap();
    assert!(ops::delete_from_trash(&names).is_err());
    assert!(ops::empty_trash().is_err());
    assert!(info.is_file());
    fs::remove_file(&files).unwrap();
    fs::rename(&saved, &files).unwrap();
    assert_eq!(ops::restore_from_trash(&names).unwrap(), 1);
    assert_eq!(fs::read(original).unwrap(), b"test");
}

#[test]
fn cross_device_copy_preserves_links_and_aborts_on_failure() {
    let root = Sandbox::new(&env::temp_dir(), "move");
    let shm = Path::new("/dev/shm");
    if !shm.is_dir() || fs::metadata(shm).unwrap().dev() == fs::metadata(&root.0).unwrap().dev() {
        return;
    }
    let other = Sandbox::new(shm, "move");
    let src = root.0.join("src");
    let dst = other.0.join("dst");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("data"), b"abc").unwrap();
    symlink("missing", src.join("link")).unwrap();
    let progress = ops::TransferProgress::new("test", true);
    ops::move_new(&src, &dst, &progress).unwrap();
    assert_eq!(
        fs::read_link(dst.join("link")).unwrap(),
        Path::new("missing")
    );
    ops::move_new(&dst, &src, &progress).unwrap();
    // A socket is not a regular file and cannot be copied.
    let socket = std::os::unix::net::UnixListener::bind(src.join("socket")).unwrap();
    assert!(ops::move_new(&src, &dst, &progress).is_err());
    drop(socket);
    assert!(!dst.exists());
    assert_eq!(fs::read(src.join("data")).unwrap(), b"abc");
    fs::remove_file(src.join("socket")).unwrap();
    progress.cancel();
    assert!(ops::move_new(&src, &dst, &progress).is_err());
    assert!(src.is_dir() && !dst.exists());
}

#[test]
fn create_empty_file_rejects_broken_symlink() {
    let root = Sandbox::new(&env::temp_dir(), "empty-file");
    let missing_target = root.0.join("missing_target");
    let broken_link = root.0.join("broken_link");
    symlink(&missing_target, &broken_link).unwrap();

    assert!(ops::create_empty_file(&root.0, "broken_link").is_err());
    assert!(!missing_target.exists());
    assert_eq!(fs::read_link(&broken_link).unwrap(), missing_target);

    let created = ops::create_empty_file(&root.0, "regular.txt").unwrap();
    assert!(created.is_file());
    assert!(ops::create_empty_file(&root.0, "regular.txt").is_err());
}

#[test]
fn interrupted_copy_leaves_no_staging_or_partial_residue() {
    let root = Sandbox::new(&env::temp_dir(), "staging");
    let src = root.0.join("src");
    let dst_dir = root.0.join("dst");
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dst_dir).unwrap();
    fs::write(src.join("ok.txt"), b"hello").unwrap();
    let socket = std::os::unix::net::UnixListener::bind(src.join("sock")).unwrap();

    let prog = ops::TransferProgress::new("copy", true);
    let err = ops::copy_paths_tracked(std::slice::from_ref(&src), &dst_dir, &prog).unwrap_err();
    drop(socket);

    assert!(err.completed.is_empty());
    assert!(fs::read_dir(&dst_dir).unwrap().next().is_none());

    fs::remove_file(src.join("sock")).unwrap();
    prog.cancel();
    let err = ops::copy_paths_tracked(std::slice::from_ref(&src), &dst_dir, &prog).unwrap_err();
    assert!(err.completed.is_empty());
    assert!(fs::read_dir(&dst_dir).unwrap().next().is_none());
}

#[test]
fn partial_batch_transfers_keep_completed_history_and_report_error() {
    let root = Sandbox::new(&env::temp_dir(), "partial-batch");
    let src_dir = root.0.join("src");
    let dst_dir = root.0.join("dst");
    fs::create_dir(&src_dir).unwrap();
    fs::create_dir(&dst_dir).unwrap();

    let good = src_dir.join("good.txt");
    fs::write(&good, b"good").unwrap();
    let bad = src_dir.join("bad");
    fs::create_dir(&bad).unwrap();
    fs::write(bad.join("inside.txt"), b"inside").unwrap();
    let socket = std::os::unix::net::UnixListener::bind(bad.join("sock")).unwrap();
    let third = src_dir.join("third.txt");
    fs::write(&third, b"third").unwrap();

    let prog = ops::TransferProgress::new("copy-batch", true);
    let err = ops::copy_paths_tracked(&[good.clone(), bad.clone(), third.clone()], &dst_dir, &prog)
        .unwrap_err();
    assert_eq!(err.completed, vec![dst_dir.join("good.txt")]);
    assert_eq!(fs::read(dst_dir.join("good.txt")).unwrap(), b"good");
    assert!(!dst_dir.join("bad").exists());
    assert!(!dst_dir.join("third.txt").exists());
    assert_eq!(fs::read_dir(&dst_dir).unwrap().count(), 1);

    let dup_err = ops::duplicate_paths(&[good.clone(), bad.clone()]).unwrap_err();
    drop(socket);
    assert_eq!(dup_err.completed.len(), 1);
    assert!(dup_err.completed[0].is_file());
    assert!(!src_dir.join("bad (cópia)").exists());

    let move_dst = root.0.join("move_dst");
    fs::create_dir(&move_dst).unwrap();
    let missing = src_dir.join("does_not_exist");
    let move_prog = ops::TransferProgress::new("move-batch", true);
    let move_err =
        ops::move_paths_tracked(&[third.clone(), missing], &move_dst, &move_prog).unwrap_err();
    assert_eq!(
        move_err.completed,
        vec![(third.clone(), move_dst.join("third.txt"))]
    );
    assert!(!third.exists());
    assert_eq!(fs::read(move_dst.join("third.txt")).unwrap(), b"third");
}

#[test]
fn undo_preserves_pending_items_on_failure() {
    let root = Sandbox::new(&env::temp_dir(), "undo-move");
    let src_dir = root.0.join("src");
    let dst_dir = root.0.join("dst");
    fs::create_dir(&src_dir).unwrap();
    fs::create_dir(&dst_dir).unwrap();

    let src_a = src_dir.join("a.txt");
    let src_b = src_dir.join("b.txt");
    fs::write(&src_a, b"aaa").unwrap();
    fs::write(&src_b, b"bbb").unwrap();

    let prog = ops::TransferProgress::new("move", true);
    let pairs = ops::move_paths_tracked(&[src_a.clone(), src_b.clone()], &dst_dir, &prog).unwrap();
    let dst_a = dst_dir.join("a.txt");
    assert_eq!(pairs.len(), 2);

    // Block restoring a.txt so b.txt succeeds (reverse order) and a.txt remains pending.
    fs::write(&src_a, b"blocker").unwrap();
    let partial = ops::execute_undo_op(ops::UndoOp::Move(pairs));
    assert_eq!(partial.undone, 1);
    assert!(partial.error.is_some());
    assert_eq!(
        partial.remaining,
        Some(ops::UndoOp::Move(vec![(src_a.clone(), dst_a.clone())]))
    );
    assert_eq!(fs::read(&src_b).unwrap(), b"bbb");
    assert_eq!(fs::read(&dst_a).unwrap(), b"aaa");

    // Resolve blocker and retry pending undo.
    fs::remove_file(&src_a).unwrap();
    let final_outcome = ops::execute_undo_op(partial.remaining.unwrap());
    assert_eq!(final_outcome.undone, 1);
    assert!(final_outcome.error.is_none());
    assert!(final_outcome.remaining.is_none());
    assert_eq!(fs::read(&src_a).unwrap(), b"aaa");

    // Rename undo failure keeps the Rename op pending.
    let ren_from = root.0.join("ren_from.txt");
    let ren_to = root.0.join("ren_to.txt");
    fs::write(&ren_from, b"blocker").unwrap();
    fs::write(&ren_to, b"moved").unwrap();
    let ren_out = ops::execute_undo_op(ops::UndoOp::Rename {
        from: ren_from.clone(),
        to: ren_to.clone(),
    });
    assert_eq!(ren_out.undone, 0);
    assert!(ren_out.error.is_some());
    assert_eq!(
        ren_out.remaining,
        Some(ops::UndoOp::Rename {
            from: ren_from,
            to: ren_to,
        })
    );
}

#[test]
fn undo_trash_and_created_preserve_pending_on_failure() {
    if env::var_os("TANA_SANDBOX_UNDO").is_none() {
        let home = Sandbox::new(&env::temp_dir(), "undo-trash");
        let status = Command::new(env::current_exe().unwrap())
            .env("HOME", &home.0)
            .env("TANA_SANDBOX_UNDO", &home.0)
            .args([
                "--exact",
                "undo_trash_and_created_preserve_pending_on_failure",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let home = PathBuf::from(env::var_os("TANA_SANDBOX_UNDO").unwrap());
    use std::os::unix::ffi::OsStrExt;
    let link = home.join(std::ffi::OsStr::from_bytes(b"link-\xff"));
    symlink("missing", &link).unwrap();
    let names = ops::move_to_trash_tracked(std::slice::from_ref(&link)).unwrap();
    fs::write(&link, b"ocupado").unwrap();
    let blocked = ops::execute_undo_op(ops::UndoOp::Trash(names.clone()));
    assert_eq!(blocked.remaining, Some(ops::UndoOp::Trash(names)));
    assert_eq!(fs::read(&link).unwrap(), b"ocupado");
    fs::remove_file(&link).unwrap();
    assert_eq!(ops::execute_undo_op(blocked.remaining.unwrap()).undone, 1);
    assert_eq!(fs::read_link(&link).unwrap(), Path::new("missing"));

    let f1 = home.join("f1.txt");
    let f2 = home.join("f2.txt");
    fs::write(&f1, b"1").unwrap();
    fs::write(&f2, b"2").unwrap();

    let names = ops::move_to_trash_tracked(&[f1.clone(), f2.clone()]).unwrap();
    assert_eq!(names.len(), 2);

    // Corrupt second trashinfo so restoring f1 succeeds and f2 remains pending.
    let info2 = ops::trash_root()
        .join("info")
        .join(format!("{}.trashinfo", names[1]));
    fs::remove_file(&info2).unwrap();

    let out = ops::execute_undo_op(ops::UndoOp::Trash(names.clone()));
    assert_eq!(out.undone, 1);
    assert!(out.error.is_some());
    assert_eq!(
        out.remaining,
        Some(ops::UndoOp::Trash(vec![names[1].clone()]))
    );
    assert_eq!(fs::read(&f1).unwrap(), b"1");

    // UndoOp::Created: first exists and gets trashed, second is missing and stays pending.
    let c1 = home.join("c1.txt");
    let c2 = home.join("c2_missing.txt");
    fs::write(&c1, b"created").unwrap();
    let out_created = ops::execute_undo_op(ops::UndoOp::Created(vec![c1.clone(), c2.clone()]));
    assert_eq!(out_created.undone, 1);
    assert!(out_created.error.is_some());
    assert_eq!(out_created.remaining, Some(ops::UndoOp::Created(vec![c2])));
    assert!(!c1.exists());
}

#[test]
fn measure_tree_respects_cancellation() {
    let root = Sandbox::new(&env::temp_dir(), "measure-cancel");
    let sub = root.0.join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("a.bin"), b"12345").unwrap();
    fs::write(sub.join("b.bin"), b"67890").unwrap();

    let prog = ops::TransferProgress::new("measure", true);
    assert_eq!(
        ops::measure_tree(std::slice::from_ref(&sub), &prog),
        Some((10, 2))
    );

    prog.cancel();
    assert_eq!(ops::measure_tree(std::slice::from_ref(&sub), &prog), None);

    let dst = root.0.join("dst");
    fs::create_dir(&dst).unwrap();
    let err = ops::copy_paths_tracked(std::slice::from_ref(&sub), &dst, &prog).unwrap_err();
    assert!(err.completed.is_empty());
    assert!(fs::read_dir(&dst).unwrap().next().is_none());
}

#[test]
fn search_finds_all_and_deep_matches_without_following_links() {
    let root = Sandbox::new(&env::temp_dir(), "search");
    let deep = root.0.join("target/b/c/d/e/f/g");
    fs::create_dir_all(&deep).unwrap();
    for i in 0..405 {
        fs::write(root.0.join(format!("match-{i}")), b"x").unwrap();
    }
    fs::write(deep.join("match-deep"), b"x").unwrap();
    fs::write(root.0.join(".match-hidden"), b"x").unwrap();
    symlink(&root.0, deep.join("back")).unwrap();
    let (results, skipped) = ops::search_recursive_dir(
        &root.0,
        "match",
        false,
        |_| {},
        &std::sync::atomic::AtomicBool::new(false),
    );
    assert_eq!(skipped, 0);
    assert_eq!(results.len(), 406);
    assert!(
        results
            .iter()
            .any(|r| r.entry.path == deep.join("match-deep"))
    );
}

#[test]
fn search_crosses_previous_directory_limit() {
    let root = Sandbox::new(&env::temp_dir(), "wide-search");
    for i in 0..2520 {
        let dir = root.0.join(i.to_string());
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("alvo.txt"), b"x").unwrap();
    }
    let (hits, errors) = ops::search_recursive_dir(
        &root.0,
        "alvo.txt",
        false,
        |_| {},
        &std::sync::atomic::AtomicBool::new(false),
    );
    assert_eq!(errors, 0);
    assert_eq!(hits.len(), 2520);
}
