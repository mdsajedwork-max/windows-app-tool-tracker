//! recycle_all moves several paths in one call and leaves a locked file behind.
/// Puts two tiny files in the real Recycle Bin: `cargo test -p common -- --ignored`.
#[test]
#[ignore]
fn moves_many_and_skips_locked() {
    let dir = std::env::temp_dir().join(format!("toolshed-recycle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let paths: Vec<String> = (0..3)
        .map(|i| {
            let p = dir.join(format!("f{i}.tmp"));
            std::fs::write(&p, b"x").unwrap();
            p.to_string_lossy().to_string()
        })
        .collect();
    common::recycle_all(&paths[..2]).unwrap();
    assert!(!std::path::Path::new(&paths[0]).exists() && !std::path::Path::new(&paths[1]).exists());
    // A file opened without sharing cannot be moved.
    use std::os::windows::fs::OpenOptionsExt;
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&paths[2])
        .unwrap();
    assert!(common::recycle(&paths[2]).is_err());
    drop(lock);
    std::fs::remove_dir_all(&dir).ok();
}
