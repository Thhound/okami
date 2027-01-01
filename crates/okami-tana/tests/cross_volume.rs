use okami_tana::fs_ops::{TransferProgress, move_new};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};

#[test]
#[ignore = "requires two writable filesystems and an unprivileged user"]
fn published_file_survives_failed_cleanup() {
    let tmp = std::env::temp_dir();
    let other = Path::new("/dev/shm");
    assert_ne!(
        fs::metadata(&tmp).unwrap().dev(),
        fs::metadata(other).unwrap().dev()
    );
    let name = format!("tana-exdev-{}", std::process::id());
    let from = tmp.join(&name);
    let to = other.join(&name);
    fs::create_dir(&from).unwrap();
    fs::create_dir(&to).unwrap();
    let src = from.join("teste");
    let dst = to.join("teste");
    fs::write(&src, b"conteudo").unwrap();
    fs::set_permissions(&from, fs::Permissions::from_mode(0o500)).unwrap();
    let result = move_new(&src, &dst, &TransferProgress::new("teste", true));
    fs::set_permissions(&from, fs::Permissions::from_mode(0o700)).unwrap();
    let original = fs::read(&src);
    let published = fs::read(&dst);
    fs::remove_dir_all(from).unwrap();
    fs::remove_dir_all(to).unwrap();
    assert!(result.unwrap_err().contains("Limpeza da origem incompleta"));
    assert_eq!(original.unwrap(), b"conteudo");
    assert_eq!(published.unwrap(), b"conteudo");
}
