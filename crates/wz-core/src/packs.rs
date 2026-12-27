//! 데이터 루트의 `Packs` 폴더(`Data/Packs/*.ms`, `*.mn`).
//!
//! 게임은 `Mob`·`Skill` 같은 폴더의 이미지를 이 팩들로 옮겨 담기도 한다. 엔트리 이름은 데이터
//! 루트부터의 전체 경로(`Mob/0100100.img`)다. 원본은 `Base.wz` 를 열 때 이 팩들을 같은 트리에
//! 덧붙인다(`MainForm.openWz`, `Ms_File.GetDirTree`). 이미 있는 이미지는 팩의 것이 덮는다.

use std::io;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use wz_error::Result as WzResult;

use crate::dirtree::DirTree;
use crate::WzArchive;

/// 원본이 여는 순서의 확장자.
const EXTENSIONS: [&str; 2] = ["ms", "mn"];

/// `data_root/Packs` 의 팩 파일. `.ms` 다음 `.mn` 이고 각각 이름순이다. 폴더가 없으면 빈 목록.
///
/// # Errors
///
/// 폴더가 있는데 읽지 못하면 오류.
pub fn files(data_root: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(data_root.join("Packs")) {
        Ok(entries) => entries,
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(Vec::new())
        }
        Err(err) => return Err(err),
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let order = path.extension().and_then(|ext| {
            EXTENSIONS
                .iter()
                .position(|want| ext.eq_ignore_ascii_case(want))
        });
        if let Some(order) = order.filter(|_| path.is_file()) {
            found.push((order, path));
        }
    }
    found.sort();
    Ok(found.into_iter().map(|(_, path)| path).collect())
}

/// 팩들의 디렉터리 트리를 읽는다. 엔트리 테이블을 모두 풀어야 해서 여러 스레드로 나눈다. 팩은 트리를
/// 읽는 대로 닫으므로 팩이 많아도 함께 열린 파일은 스레드 수만큼이다. 결과는 `files` 순서다.
///
/// 팩을 열기 전마다 `cancelled` 를 본다. 참이면 남은 팩을 열지 않고 `None` 이다.
pub fn read_trees(
    files: &[PathBuf],
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<WzResult<DirTree>>> {
    files
        .par_iter()
        .map(|path| {
            (!cancelled()).then(|| WzArchive::open(path).and_then(|archive| archive.read_tree()))
        })
        .collect()
}

/// `Mob_00003.ms` 는 `Mob` 폴더의 팩이다. 번호가 없는 이름이면 `None`. 이름이 폴더와 다른 팩도 있을 수
/// 있으므로 트리를 읽지 못할 때만 쓴다.
#[must_use]
pub fn folder_of(file: &Path) -> Option<&str> {
    let (folder, number) = file.file_stem()?.to_str()?.rsplit_once('_')?;
    (!folder.is_empty() && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .then_some(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cancelled_read_opens_no_more_packs() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let files = vec![PathBuf::from("없는 팩.ms"); 64];
        let read = |cancelled: &(dyn Fn() -> bool + Sync)| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .build()
                .unwrap()
                .install(|| read_trees(&files, cancelled))
        };
        assert_eq!(read(&|| false).map(|trees| trees.len()), Some(64));

        let asked = AtomicUsize::new(0);
        let trees = read(&|| asked.fetch_add(1, Ordering::Relaxed) >= 3);
        assert!(trees.is_none());
        assert_eq!(asked.into_inner(), 4);
    }

    #[test]
    fn folder_of_needs_a_number() {
        assert_eq!(folder_of(Path::new("Packs/Mob_00003.ms")), Some("Mob"));
        assert_eq!(folder_of(Path::new("Mob.ms")), None);
        assert_eq!(folder_of(Path::new("Mob_x.ms")), None);
        assert_eq!(folder_of(Path::new("_1.ms")), None);
    }
}
