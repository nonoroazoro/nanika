use super::extract_package_with_limit;
use crate::ExtensionPackageError;
use std::io::Write;
use zip::write::SimpleFileOptions;

#[test]
fn streaming_copy_rejects_entries_exceeding_expanded_limit() {
    let root = std::env::temp_dir().join(format!(
        "nanika-zip-stream-limit-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let archive_path = root.join("large.nanika");
    {
        let file = std::fs::File::create(&archive_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        writer
            .start_file(
                "payload.bin",
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
            )
            .unwrap();
        writer.write_all(&vec![0_u8; 4096]).unwrap();
        writer.finish().unwrap();
    }
    let dest = root.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    let error = extract_package_with_limit(&archive_path, &dest, 1024)
        .expect_err("entry exceeding expanded size limit must fail");
    assert!(
        matches!(
            &error,
            ExtensionPackageError::Manifest(message) if message.contains("expanded size limit")
        ),
        "unexpected error: {error}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn forged_header_size_cannot_bypass_bounded_copy() {
    let root = std::env::temp_dir().join(format!(
        "nanika-zip-forged-limit-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let archive_path = root.join("forged.nanika");
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        writer
            .start_file(
                "payload.bin",
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
            )
            .unwrap();
        writer.write_all(&vec![0_u8; 4096]).unwrap();
        writer.finish().unwrap();
    }
    let mut bytes = cursor.into_inner();
    let needle = 4096_u32.to_le_bytes();
    let forged = 16_u32.to_le_bytes();
    let mut patched = 0;
    for index in 0..=bytes.len() - 4 {
        if bytes[index..index + 4] == needle {
            bytes[index..index + 4].copy_from_slice(&forged);
            patched += 1;
        }
    }
    assert!(patched >= 2);
    std::fs::write(&archive_path, &bytes).unwrap();

    let dest = root.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    assert!(extract_package_with_limit(&archive_path, &dest, 1024).is_err());
    let written = std::fs::metadata(dest.join("payload.bin"))
        .map(|meta| meta.len())
        .unwrap_or(0);
    assert!(written <= 1025, "bounded copy wrote {written} bytes");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn forged_compressed_size_exceeding_archive_size_is_rejected() {
    let root = std::env::temp_dir().join(format!(
        "nanika-zip-forged-compressed-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let archive_path = root.join("forged-compressed.nanika");
    let mut cursor = std::io::Cursor::new(Vec::new());
    let payload = b"small payload for forged compressed size test".repeat(8);
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        writer
            .start_file(
                "payload.bin",
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)
            )
            .unwrap();
        writer.write_all(&payload).unwrap();
        writer.finish().unwrap();
    }
    let mut bytes = cursor.into_inner();
    let cd_sig = b"PK\x01\x02";
    let cd_offset = bytes
        .windows(4)
        .position(|window| window == cd_sig)
        .expect("central directory header");
    let forged = ((bytes.len() as u32) + 1024).to_le_bytes();
    bytes[cd_offset + 20..cd_offset + 24].copy_from_slice(&forged);
    std::fs::write(&archive_path, &bytes).unwrap();

    let dest = root.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    let error = extract_package_with_limit(&archive_path, &dest, 1024 * 1024)
        .expect_err("forged compressed_size larger than archive file must fail");
    assert!(
        matches!(
            &error,
            ExtensionPackageError::Manifest(message) if message.contains("compressed size exceeds archive size")
        ),
        "unexpected error: {error}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn overlapping_compressed_entries_exceeding_archive_size_are_rejected() {
    let root = std::env::temp_dir().join(format!(
        "nanika-zip-overlapping-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let archive_path = root.join("overlapping.nanika");
    let mut cursor = std::io::Cursor::new(Vec::new());
    let payload = b"entry-payload-";
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        for name in ["a.bin", "b.bin"] {
            writer
                .start_file(
                    name,
                    SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated)
                )
                .unwrap();
            writer.write_all(payload).unwrap();
        }
        writer.finish().unwrap();
    }
    let mut bytes = cursor.into_inner();
    let per_entry = (bytes.len() as u32) - 20;
    let cd_sig = b"PK\x01\x02";
    let mut patched = 0;
    for index in 0..=bytes.len() - 4 {
        if &bytes[index..index + 4] == cd_sig {
            // Keep each entry <= archive_size so only cumulative compressed size exceeds the archive.
            bytes[index + 20..index + 24].copy_from_slice(&per_entry.to_le_bytes());
            patched += 1;
        }
    }
    assert_eq!(patched, 2);
    std::fs::write(&archive_path, &bytes).unwrap();

    let dest = root.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    let error = extract_package_with_limit(&archive_path, &dest, 10 * 1024 * 1024)
        .expect_err("cumulative compressed size exceeding archive size must fail");
    assert!(
        matches!(
            &error,
            ExtensionPackageError::Manifest(message) if message.contains("compressed entries exceed archive size")
        ),
        "unexpected error: {error}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn streaming_copy_bounds_forged_ratio_bomb_writes() {
    let root = std::env::temp_dir().join(format!(
        "nanika-zip-stream-ratio-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let archive_path = root.join("ratio-bomb.nanika");
    let mut cursor = std::io::Cursor::new(Vec::new());
    let real_len = 2 * 1024 * 1024_u32;
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        writer
            .start_file(
                "payload.bin",
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
            )
            .unwrap();
        writer.write_all(&vec![0_u8; real_len as usize]).unwrap();
        writer.finish().unwrap();
    }
    let mut bytes = cursor.into_inner();
    let needle = real_len.to_le_bytes();
    let forged = 512_000_u32.to_le_bytes();
    let mut patched = 0;
    for index in 0..=bytes.len() - 4 {
        if bytes[index..index + 4] == needle {
            bytes[index..index + 4].copy_from_slice(&forged);
            patched += 1;
        }
    }
    assert!(patched >= 2);
    std::fs::write(&archive_path, &bytes).unwrap();

    let dest = root.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    assert!(extract_package_with_limit(&archive_path, &dest, 64 * 1024 * 1024).is_err());
    let written = std::fs::metadata(dest.join("payload.bin"))
        .map(|meta| meta.len())
        .unwrap_or(0);
    assert!(
        written <= 1024 * 1024 + 1,
        "ratio bomb wrote {written} bytes"
    );
    std::fs::remove_dir_all(root).unwrap();
}
