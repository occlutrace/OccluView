//! Tests for the ASCII STL reader and its memory estimate.

use super::*;

const SINGLE_FACET: &str = "solid example
  facet normal 0 0 1
    outer loop
      vertex 0 0 0
      vertex 1 0 0
      vertex 0 1 0
    endloop
  endfacet
endsolid example\n";

#[test]
fn memory_estimate_accounts_for_facets_on_the_same_line() {
    let single_line = SINGLE_FACET
        .split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(
        read(single_line.as_bytes())
            .expect("one-line STL")
            .triangle_count(),
        1
    );
    let multiline_geometry =
        estimate_peak_bytes(SINGLE_FACET.as_bytes()).expect("estimate") - SINGLE_FACET.len() as u64;
    let single_line_geometry =
        estimate_peak_bytes(single_line.as_bytes()).expect("estimate") - single_line.len() as u64;
    assert_eq!(single_line_geometry, multiline_geometry);
}

#[test]
fn reads_every_solid_block() {
    let second = SINGLE_FACET.replace("example", "second");
    let text = format!("{SINGLE_FACET}{second}");
    let mesh = read(text.as_bytes()).expect("two solid blocks");
    assert_eq!(
        mesh.triangle_count(),
        2,
        "each solid block contributes its facet"
    );
    assert_eq!(
        mesh.vertices().len(),
        6,
        "each of the two facets contributes three vertices"
    );
}

#[test]
fn reads_solid_names_containing_spaces() {
    let text = SINGLE_FACET.replace("solid example", "solid upper jaw archive");
    assert_eq!(
        read(text.as_bytes())
            .expect("multiword solid name")
            .triangle_count(),
        1
    );
}

#[test]
fn reads_a_solid_name_with_utf8_text() {
    let text = SINGLE_FACET.replace("example", "Oberkiefer ä");
    assert_eq!(
        crate::stl::read(text.as_bytes())
            .expect("UTF-8 solid name")
            .triangle_count(),
        1
    );
}

#[test]
fn looks_like_ascii_detects_text() {
    assert!(looks_like_ascii(SINGLE_FACET.as_bytes()));
}

#[test]
fn looks_like_ascii_rejects_binary_with_solid_prefix() {
    let mut bytes = vec![0u8; 200];
    bytes[..5].copy_from_slice(b"solid");
    bytes[5] = b' ';
    bytes[84] = 0xFF;
    bytes[85] = 0x00;
    bytes[86] = 0x80;
    bytes[87] = 0x3F;
    assert!(!looks_like_ascii(&bytes));
}

#[test]
fn reads_a_single_facet() {
    let mesh = read(SINGLE_FACET.as_bytes()).expect("valid ASCII STL");
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.vertices().len(), 3);
    assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
    for v in mesh.vertices() {
        assert_eq!(v.normal, [0.0, 0.0, 1.0]);
    }
}

#[test]
fn rejects_non_utf8() {
    let mut bytes = SINGLE_FACET.as_bytes().to_vec();
    bytes[20] = 0xFF;
    assert!(read(&bytes).is_err());
}

#[test]
fn rejects_a_multibyte_character_in_the_signature_without_panicking() {
    let error = read("soliя\n".as_bytes()).expect_err("invalid STL signature");
    assert!(matches!(error, FormatError::BadSignature { .. }));
}

#[test]
fn tolerates_missing_endsolid() {
    let no_end = "solid x
  facet normal 0 1 0
    outer loop
      vertex 0 0 0
      vertex 1 0 0
      vertex 0 0 1
    endloop
  endfacet\n";
    let mesh = read(no_end.as_bytes()).expect("missing endsolid is tolerated");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn a_truncated_facet_reports_the_file_length() {
    let text = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\n";
    let error = read(text.as_bytes()).expect_err("a facet missing two vertices");
    assert!(matches!(
        error,
        FormatError::Truncated { expected, got, .. } if got == text.len() && expected == got + 1
    ));
}

#[test]
fn errors_on_empty_facets() {
    assert!(read(b"solid\nendsolid\n").is_err());
}

#[test]
fn case_insensitive_keywords() {
    let upper = "SOLID x
  FACET NORMAL 0 0 1
    OUTER LOOP
      VERTEX 0 0 0
      VERTEX 1 0 0
      VERTEX 0 1 0
    ENDLOOP
  ENDFACET
ENDSOLID\n";
    let mesh = read(upper.as_bytes()).expect("case-insensitive parse");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn a_facet_without_a_normal_line_gets_a_reconstructed_normal() {
    let text = "solid x
  facet
    outer loop
      vertex 0 0 0
      vertex 1 0 0
      vertex 0 1 0
    endloop
  endfacet
endsolid x\n";
    let mesh = read(text.as_bytes()).expect("a facet without a normal line");
    assert_eq!(mesh.triangle_count(), 1);
    for vertex in mesh.vertices() {
        assert_eq!(vertex.normal, [0.0, 0.0, 1.0]);
    }
}

#[test]
fn ascii_stl_solid_section_table_is_covered_by_the_estimate() {
    const SECTIONS: usize = 100_000;
    let text = "solid\n".repeat(SECTIONS);
    let bytes = text.as_bytes();
    assert!(looks_like_ascii(bytes));
    assert_eq!(solid_sections(&text).len(), SECTIONS);
    assert!(crate::stl::read(bytes).is_err());

    let estimate = crate::stl::estimate_peak_bytes(bytes).expect("ASCII STL estimate");
    let table = u64::try_from(SECTIONS).expect("section count fits")
        * u64::try_from(size_of::<&str>()).expect("slice size fits");
    let held_bytes = u64::try_from(bytes.len()).expect("length fits");
    assert!(
        estimate >= held_bytes + table,
        "estimate {estimate} does not cover the held file plus the solid section table \
         ({table} bytes)"
    );
}

#[test]
fn audit_formats_059_1_facet_estimate_covers_solid_section_table() {
    const SECTIONS: usize = 1_000;
    let mut text = "solid\n".repeat(SECTIONS);
    text.push_str(SINGLE_FACET);
    let bytes = text.as_bytes();
    assert!(looks_like_ascii(bytes));
    let mesh = crate::stl::read(bytes).expect("empty solids and one facet read");
    assert_eq!(mesh.triangle_count(), 1);

    let estimate = crate::stl::estimate_peak_bytes(bytes).expect("ASCII STL estimate");
    let table = u64::try_from(SECTIONS + 1).expect("section count fits")
        * u64::try_from(size_of::<&str>()).expect("slice size fits");
    let held_bytes = u64::try_from(bytes.len()).expect("length fits");
    assert!(
        estimate >= held_bytes + table,
        "estimate {estimate} does not cover the held file plus {} solid sections ({table} bytes)",
        SECTIONS + 1
    );
}

#[test]
fn audit_formats_059_4_solid_name_with_a_keyword_reads() {
    for name in ["facet", "endsolid"] {
        let text = format!(
            "solid {name}\n  facet normal 0 0 1\n    outer loop\n\
             vertex 0 0 0\n      vertex 1 0 0\n      vertex 0 1 0\n\
             endloop\n  endfacet\nendsolid {name}\n"
        );
        let mesh = crate::stl::read(text.as_bytes())
            .unwrap_or_else(|error| panic!("solid name {name:?}: {error}"));
        assert_eq!(mesh.triangle_count(), 1, "solid name {name:?}");
    }
}
