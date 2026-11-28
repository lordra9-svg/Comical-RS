//! Behavior tests for the archive slice.

use std::fs;
use std::path::Path;

use comical_archive::{
    ArchiveError, ComicArchive, OpenOptions, format_for, open, open_with_options,
};
use tempfile::TempDir;
use xtask::{
    FixtureEntry, RarFixtureOptions, RarVersion, ZipEncryption, ZipMethod, write_7z,
    write_7z_encrypted, write_corrupt, write_cp437_zip, write_rar, write_rar_volume_set,
    write_rar_with_options, write_zip,
};

const PAGE_A: &[u8] = b"\x89PNG\r\n\x1a\npage-a";
const PAGE_B: &[u8] = b"\xff\xd8\xff\xe0page-b";
const PAGE_C: &[u8] = b"\x89PNG\r\n\x1a\npage-c";
const PAGE_D: &[u8] = b"GIF89a page-d";

fn names(archive: &dyn ComicArchive) -> Vec<&str> {
    archive
        .pages()
        .iter()
        .map(|page| page.name.as_str())
        .collect()
}

fn open_path(path: &Path) -> Box<dyn ComicArchive> {
    open(path).unwrap_or_else(|error| panic!("open {}: {error}", path.display()))
}

#[test]
fn zip_store_filters_and_sorts_pages() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("book.cbz");
    let entries = [
        FixtureEntry::new("page10.png", PAGE_A),
        FixtureEntry::new("page2.PNG", PAGE_B),
        FixtureEntry::new("sub/Page1.jpg", PAGE_C),
        FixtureEntry::new("cover.jpeg", PAGE_D),
        FixtureEntry::new("anim.GIF", PAGE_A),
        FixtureEntry::new("notes.txt", b"not a page"),
        FixtureEntry::new("fake.png.txt", b"still not a page"),
    ];
    write_zip(&path, &entries, ZipMethod::Store, ZipEncryption::None, None).unwrap();

    let archive = open_path(&path);
    assert_eq!(
        names(archive.as_ref()),
        vec![
            "anim.GIF",
            "cover.jpeg",
            "page10.png",
            "page2.PNG",
            "sub/Page1.jpg"
        ]
    );
    let sizes: Vec<u64> = archive.pages().iter().map(|page| page.size).collect();
    assert_eq!(
        sizes,
        vec![
            PAGE_A.len() as u64,
            PAGE_D.len() as u64,
            PAGE_A.len() as u64,
            PAGE_B.len() as u64,
            PAGE_C.len() as u64
        ]
    );
    assert_eq!(format_for(&path), Some(comical_archive::ArchiveFormat::Zip));
}

#[test]
fn zip_deflate_extracts_exact_bytes() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("book.zip");
    let entries = [
        FixtureEntry::new("a.png", PAGE_A),
        FixtureEntry::new("b.jpg", PAGE_B),
        FixtureEntry::new("c.gif", PAGE_C),
    ];
    write_zip(
        &path,
        &entries,
        ZipMethod::Deflate,
        ZipEncryption::None,
        None,
    )
    .unwrap();

    let mut archive = open_path(&path);
    assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A);
    assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_B);
    assert_eq!(archive.read_page(2, 1024).unwrap(), PAGE_C);
}

#[test]
fn zip_aes256_password_is_supported_and_wrong_password_is_rejected() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("secret.cbz");
    let entries = [FixtureEntry::new("secret.png", PAGE_A)];
    write_zip(
        &path,
        &entries,
        ZipMethod::Deflate,
        ZipEncryption::Aes256,
        Some("open-sesame"),
    )
    .unwrap();

    let mut locked = open_path(&path);
    assert!(matches!(
        locked.read_page(0, 1024),
        Err(ArchiveError::PasswordRequired)
    ));

    let mut wrong =
        open_with_options(&path, OpenOptions::new().with_password(Some("wrong"))).unwrap();
    assert!(matches!(
        wrong.read_page(0, 1024),
        Err(ArchiveError::BadPassword)
    ));

    let mut archive =
        open_with_options(&path, OpenOptions::new().with_password(Some("open-sesame"))).unwrap();
    assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A);
}

#[test]
fn rar_lists_and_extracts() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("book.cbr");
    let entries = [
        FixtureEntry::new("b.png", PAGE_B),
        FixtureEntry::new("A.jpg", PAGE_A),
        FixtureEntry::new("sub/c.JPEG", PAGE_C),
        FixtureEntry::new("readme.txt", b"not a page"),
    ];
    write_rar(&path, &entries, None).unwrap();

    let mut archive = open_path(&path);
    assert_eq!(
        names(archive.as_ref()),
        vec!["A.jpg", "b.png", "sub/c.JPEG"]
    );
    assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A);
    assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_B);
    assert_eq!(archive.read_page(2, 1024).unwrap(), PAGE_C);
}

#[test]
fn rar_password_is_supported_and_wrong_password_is_rejected() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("secret.cbr");
    let entries = [FixtureEntry::new("secret.png", PAGE_A)];
    write_rar(&path, &entries, Some("open-sesame")).unwrap();

    let mut locked = open_path(&path);
    assert!(matches!(
        locked.read_page(0, 1024),
        Err(ArchiveError::PasswordRequired)
    ));

    let mut wrong =
        open_with_options(&path, OpenOptions::new().with_password(Some("wrong"))).unwrap();
    assert!(matches!(
        wrong.read_page(0, 1024),
        Err(ArchiveError::BadPassword)
    ));

    let mut archive =
        open_with_options(&path, OpenOptions::new().with_password(Some("open-sesame"))).unwrap();
    assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A);
}

#[test]
fn rar_versions_from_14_through_7_list_and_extract_exact_bytes() {
    for version in [
        RarVersion::Rar14,
        RarVersion::Rar15,
        RarVersion::Rar20,
        RarVersion::Rar29,
        RarVersion::Rar30,
        RarVersion::Rar40,
        RarVersion::Rar50,
        RarVersion::Rar70,
    ] {
        let directory = TempDir::new().unwrap();
        let path = directory.path().join(format!("{version:?}.cbr"));
        let entries = [
            FixtureEntry::new("b.png", PAGE_B),
            FixtureEntry::new("A.jpg", PAGE_A),
            FixtureEntry::new("sub/c.JPEG", PAGE_C),
            FixtureEntry::new("readme.txt", b"not a page"),
        ];
        write_rar_with_options(
            &path,
            &entries,
            RarFixtureOptions {
                version,
                ..RarFixtureOptions::default()
            },
        )
        .unwrap();

        let mut archive = open_path(&path);
        assert_eq!(
            names(archive.as_ref()),
            vec!["A.jpg", "b.png", "sub/c.JPEG"],
            "{version:?}"
        );
        assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A, "{version:?}");
        assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_B, "{version:?}");
        assert_eq!(archive.read_page(2, 1024).unwrap(), PAGE_C, "{version:?}");
    }
}

#[test]
fn solid_rar5_and_rar7_read_every_page() {
    for version in [RarVersion::Rar50, RarVersion::Rar70] {
        let directory = TempDir::new().unwrap();
        let path = directory.path().join(format!("solid-{version:?}.cbr"));
        let entries = [
            FixtureEntry::new("d.gif", PAGE_D),
            FixtureEntry::new("a.png", PAGE_A),
            FixtureEntry::new("c.jpg", PAGE_C),
            FixtureEntry::new("b.png", PAGE_B),
        ];
        write_rar_with_options(
            &path,
            &entries,
            RarFixtureOptions {
                version,
                solid: true,
                ..RarFixtureOptions::default()
            },
        )
        .unwrap();

        let mut archive = open_path(&path);
        assert_eq!(
            names(archive.as_ref()),
            vec!["a.png", "b.png", "c.jpg", "d.gif"],
            "{version:?}"
        );
        assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A, "{version:?}");
        assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_B, "{version:?}");
        assert_eq!(archive.read_page(2, 1024).unwrap(), PAGE_C, "{version:?}");
        assert_eq!(archive.read_page(3, 1024).unwrap(), PAGE_D, "{version:?}");
    }
}

#[test]
fn encrypted_rar5_and_rar7_data_require_the_correct_password() {
    for version in [RarVersion::Rar50, RarVersion::Rar70] {
        let directory = TempDir::new().unwrap();
        let path = directory.path().join(format!("data-{version:?}.cbr"));
        let entries = [
            FixtureEntry::new("secret.png", PAGE_A),
            FixtureEntry::new("secret2.jpg", PAGE_B),
        ];
        write_rar_with_options(
            &path,
            &entries,
            RarFixtureOptions {
                version,
                password: Some("open-sesame"),
                ..RarFixtureOptions::default()
            },
        )
        .unwrap();

        // Header data is not encrypted, so listing still works.
        let mut locked = open_path(&path);
        assert_eq!(
            names(locked.as_ref()),
            vec!["secret.png", "secret2.jpg"],
            "{version:?}"
        );
        assert!(matches!(
            locked.read_page(0, 1024),
            Err(ArchiveError::PasswordRequired)
        ));

        match open_with_options(&path, OpenOptions::new().with_password(Some("wrong"))) {
            Err(ArchiveError::BadPassword) => {}
            Ok(mut wrong) => assert!(matches!(
                wrong.read_page(0, 1024),
                Err(ArchiveError::BadPassword)
            )),
            Err(other) => panic!("expected a bad-password error, got {other}"),
        }

        let mut archive =
            open_with_options(&path, OpenOptions::new().with_password(Some("open-sesame")))
                .unwrap();
        assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A, "{version:?}");
        assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_B, "{version:?}");
    }
}

#[test]
fn encrypted_rar5_and_rar7_headers_require_the_correct_password() {
    for version in [RarVersion::Rar50, RarVersion::Rar70] {
        let directory = TempDir::new().unwrap();
        let path = directory.path().join(format!("headers-{version:?}.cbr"));
        let entries = [
            FixtureEntry::new("secret.png", PAGE_A),
            FixtureEntry::new("secret2.jpg", PAGE_B),
        ];
        write_rar_with_options(
            &path,
            &entries,
            RarFixtureOptions {
                version,
                password: Some("open-sesame"),
                encrypted_headers: true,
                ..RarFixtureOptions::default()
            },
        )
        .unwrap();

        assert!(matches!(open(&path), Err(ArchiveError::PasswordRequired)));
        assert!(matches!(
            open_with_options(&path, OpenOptions::new().with_password(Some("wrong"))),
            Err(ArchiveError::BadPassword)
        ));

        let mut archive =
            open_with_options(&path, OpenOptions::new().with_password(Some("open-sesame")))
                .unwrap();
        assert_eq!(
            names(archive.as_ref()),
            vec!["secret.png", "secret2.jpg"],
            "{version:?}"
        );
        assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A, "{version:?}");
        assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_B, "{version:?}");
    }
}

#[test]
fn multi_volume_rar_is_rejected_instead_of_silently_incomplete() {
    let directory = TempDir::new().unwrap();
    let mut first = [0u8; 2048];
    let mut second = [0u8; 2048];
    let mut state = 0x1234_5678u32;
    for byte in first.iter_mut().chain(second.iter_mut()) {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *byte = (state >> 24) as u8;
    }
    let entries = [
        FixtureEntry::new("one.png", &first),
        FixtureEntry::new("two.png", &second),
    ];
    let parts = write_rar_volume_set(
        directory.path(),
        "split",
        &entries,
        RarFixtureOptions {
            version: RarVersion::Rar50,
            ..RarFixtureOptions::default()
        },
        1024,
    )
    .unwrap();
    assert!(parts.len() > 1, "writer did not produce multiple volumes");

    for part in [&parts[0], parts.last().unwrap()] {
        match open(part) {
            Err(ArchiveError::Unsupported(message)) => {
                assert_eq!(message, "multi-volume RAR");
            }
            other => panic!(
                "expected multi-volume RAR to be unsupported, got {}",
                match other {
                    Ok(_) => "a successfully opened archive".to_owned(),
                    Err(error) => error.to_string(),
                }
            ),
        }
    }
}

#[test]
fn zip_cp437_name_without_utf8_flag_is_decoded() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("legacy-name.cbz");
    write_cp437_zip(&path, b"caf\x82.png", PAGE_A).unwrap();

    let mut archive = open_path(&path);
    assert_eq!(names(archive.as_ref()), vec!["café.png"]);
    assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A);
}

#[test]
fn sevenz_lists_and_extracts() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("book.cb7");
    let entries = [
        FixtureEntry::new("z.png", PAGE_C),
        FixtureEntry::new("a.png", PAGE_A),
        FixtureEntry::new("nested/m.jpg", PAGE_B),
        FixtureEntry::new("note.txt", b"not a page"),
    ];
    write_7z(&path, &entries).unwrap();

    let mut archive = open_path(&path);
    assert_eq!(
        names(archive.as_ref()),
        vec!["a.png", "nested/m.jpg", "z.png"]
    );
    assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A);
    assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_B);
    assert_eq!(archive.read_page(2, 1024).unwrap(), PAGE_C);
}

#[test]
fn sevenz_wrapper_directory_is_stripped_and_pages_still_read() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("wrapped.cb7");
    let entries = [
        FixtureEntry::new("Comic/z.png", PAGE_C),
        FixtureEntry::new("Comic/a.png", PAGE_A),
        FixtureEntry::new("Comic/nested/m.jpg", PAGE_B),
    ];
    write_7z(&path, &entries).unwrap();

    let mut archive = open_path(&path);
    assert_eq!(
        names(archive.as_ref()),
        vec!["a.png", "nested/m.jpg", "z.png"]
    );
    assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A);
    assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_B);
    assert_eq!(archive.read_page(2, 1024).unwrap(), PAGE_C);
}

#[test]
fn sevenz_zero_byte_entries_do_not_shift_page_ordinals() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("empty-first.cb7");
    let entries = [
        FixtureEntry::new("Comic/empty.txt", b""),
        FixtureEntry::new("Comic/first.png", PAGE_A),
        FixtureEntry::new("Comic/second.jpg", PAGE_B),
    ];
    write_7z(&path, &entries).unwrap();

    let mut archive = open_path(&path);
    assert_eq!(names(archive.as_ref()), vec!["first.png", "second.jpg"]);
    assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_A);
    assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_B);
}

#[test]
fn sevenz_aes256_password_is_supported_and_wrong_password_is_rejected() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("secret.cb7");
    let entries = [
        FixtureEntry::new("secret.png", PAGE_A),
        FixtureEntry::new("second.jpg", PAGE_B),
    ];
    write_7z_encrypted(&path, &entries, "open-sesame").unwrap();

    assert!(matches!(open(&path), Err(ArchiveError::PasswordRequired)));

    assert!(matches!(
        open_with_options(&path, OpenOptions::new().with_password(Some("wrong"))),
        Err(ArchiveError::BadPassword)
    ));

    let mut archive =
        open_with_options(&path, OpenOptions::new().with_password(Some("open-sesame"))).unwrap();
    assert_eq!(names(archive.as_ref()), vec!["second.jpg", "secret.png"]);
    assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_B);
    assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_A);
}

#[test]
fn directory_is_walked_recursively_and_sorted() {
    let directory = TempDir::new().unwrap();
    let root = directory.path();
    fs::create_dir_all(root.join("chapter/two")).unwrap();
    fs::write(root.join("z.PNG"), PAGE_A).unwrap();
    fs::write(root.join("chapter/a.jpg"), PAGE_B).unwrap();
    fs::write(root.join("chapter/two/b.JPEG"), PAGE_C).unwrap();
    fs::write(root.join("chapter/skip.txt"), b"not a page").unwrap();

    let mut archive = open_path(root);
    assert_eq!(
        names(archive.as_ref()),
        vec!["chapter/a.jpg", "chapter/two/b.JPEG", "z.PNG"]
    );
    assert_eq!(archive.read_page(0, 1024).unwrap(), PAGE_B);
    assert_eq!(archive.read_page(1, 1024).unwrap(), PAGE_C);
    assert_eq!(archive.read_page(2, 1024).unwrap(), PAGE_A);
}

#[test]
fn out_of_range_index_is_rejected() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("book.cbz");
    write_zip(
        &path,
        &[FixtureEntry::new("only.png", PAGE_A)],
        ZipMethod::Store,
        ZipEncryption::None,
        None,
    )
    .unwrap();

    let mut archive = open_path(&path);
    match archive.read_page(1, 1024) {
        Err(ArchiveError::IndexOutOfRange { index, count }) => {
            assert_eq!(index, 1);
            assert_eq!(count, 1);
        }
        other => panic!("expected out-of-range error, got {other:?}"),
    }
}

#[test]
fn entry_size_cap_is_checked_before_allocation() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("book.cbz");
    write_zip(
        &path,
        &[FixtureEntry::new("large.png", PAGE_A)],
        ZipMethod::Store,
        ZipEncryption::None,
        None,
    )
    .unwrap();

    let mut archive = open_path(&path);
    match archive.read_page(0, 4) {
        Err(ArchiveError::EntryTooLarge { name, size, limit }) => {
            assert_eq!(name, "large.png");
            assert_eq!(size, PAGE_A.len() as u64);
            assert_eq!(limit, 4);
        }
        other => panic!("expected size cap error, got {other:?}"),
    }
}

#[test]
fn every_reader_enforces_the_size_cap() {
    let directory = TempDir::new().unwrap();
    let rar = directory.path().join("book.cbr");
    let sevenz = directory.path().join("book.cb7");
    let folder = directory.path().join("folder");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("large.png"), PAGE_A).unwrap();

    write_rar(&rar, &[FixtureEntry::new("large.png", PAGE_A)], None).unwrap();
    write_7z(&sevenz, &[FixtureEntry::new("large.png", PAGE_A)]).unwrap();

    for path in [&rar, &sevenz, &folder] {
        let mut archive = open_path(path);
        assert!(
            matches!(
                archive.read_page(0, 4),
                Err(ArchiveError::EntryTooLarge { .. })
            ),
            "cap not enforced for {}",
            path.display()
        );
    }
}

#[test]
fn corrupt_archives_report_clear_errors() {
    let directory = TempDir::new().unwrap();
    for (extension, bytes) in [
        ("cbz", b"not a zip archive".as_slice()),
        ("cbr", b"not a rar archive".as_slice()),
        ("cb7", b"not a 7z archive".as_slice()),
    ] {
        let path = directory.path().join(format!("broken.{extension}"));
        write_corrupt(&path, bytes).unwrap();
        match open(&path) {
            Err(ArchiveError::Corrupt(_)) | Err(ArchiveError::Open { .. }) => {}
            other => panic!(
                "expected corrupt-archive error for {extension}, got {}",
                match other {
                    Ok(_) => "a successfully opened archive".to_owned(),
                    Err(error) => error.to_string(),
                }
            ),
        }
    }
}

#[test]
fn archives_without_images_are_errors() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("text.cbz");
    write_zip(
        &path,
        &[FixtureEntry::new("readme.txt", b"no pages here")],
        ZipMethod::Store,
        ZipEncryption::None,
        None,
    )
    .unwrap();
    assert!(matches!(open(&path), Err(ArchiveError::NoPages)));

    let empty = TempDir::new().unwrap();
    assert!(matches!(open(empty.path()), Err(ArchiveError::NoPages)));
}

#[test]
fn unsupported_extension_is_rejected() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("book.rar.txt");
    fs::write(&path, b"whatever").unwrap();
    match open(&path) {
        Err(ArchiveError::CannotOpen { .. }) => {}
        other => panic!(
            "expected unsupported extension error, got {}",
            match other {
                Ok(_) => "a successfully opened archive".to_owned(),
                Err(error) => error.to_string(),
            }
        ),
    }
}

/// Regression test for GHSA-qh76-45cr-8xrc (Zip-Slip): extracting an archive
/// whose entry name escapes the destination must fail and write nothing
/// outside the destination directory.
#[test]
fn sevenz_extraction_rejects_parent_directory_entries() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("evil.7z");
    let destination = directory.path().join("extracted");
    write_7z(&path, &[FixtureEntry::new("../escape.txt", b"escaped")]).unwrap();

    let result = sevenz_rust2::decompress_file(&path, &destination);

    assert!(
        result.is_err(),
        "traversal entry should be rejected, got {result:?}"
    );
    assert!(
        !directory.path().join("escape.txt").exists(),
        "entry was written outside the destination directory"
    );
    assert!(
        !destination.join("escape.txt").exists(),
        "entry was written into the destination despite being unsafe"
    );
}
