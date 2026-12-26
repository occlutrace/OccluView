use super::*;

fn variant_name(error: &FormatError) -> &'static str {
    match error {
        FormatError::BadSignature { .. } => "BadSignature",
        FormatError::Truncated { .. } => "Truncated",
        FormatError::Malformed { .. } => "Malformed",
        FormatError::UnsafePath { .. } => "UnsafePath",
        FormatError::TooLarge { .. } => "TooLarge",
        FormatError::MemoryBudgetExceeded { .. } => "MemoryBudgetExceeded",
        FormatError::Unsupported => "Unsupported",
        FormatError::Deferred { .. } => "Deferred",
        FormatError::Core(_) => "Core",
        FormatError::Io(_) => "Io",
    }
}

#[test]
fn reader_errors_do_not_echo_file_tokens() {
    const SECRET: &str = "patient-secret-token-7f3a";
    let stl = format!(
        "solid scan\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex {SECRET} 0 0\nendloop\nendfacet\nendsolid scan\n"
    );
    let obj = format!("v {SECRET} 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
    let ply = format!(
        "ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n{SECRET} 0 0\n"
    );

    for (format, result) in [
        ("STL", crate::stl::read(stl.as_bytes())),
        ("OBJ", crate::obj::read(obj.as_bytes())),
        ("PLY", crate::ply::read(ply.as_bytes())),
    ] {
        let error = result.expect_err("the secret token is not a valid value");
        let message = error.to_string();
        assert!(
            matches!(&error, FormatError::Malformed { .. }),
            "{format} must report a malformed file, got {error:?}"
        );
        assert!(
            !message.contains(SECRET),
            "{format} error message echoes file content: {message}"
        );
    }
}

#[test]
fn every_format_error_variant_renders_an_operator_message() {
    let cause = occluview_core::CoreError::Geometry("a triangle is degenerate".to_string());
    let variants = [
        FormatError::BadSignature {
            format: "STL",
            offset: 0,
        },
        FormatError::Truncated {
            format: "STL",
            expected: 84,
            got: 12,
        },
        FormatError::Malformed {
            format: "PLY",
            offset: 4,
            reason: "vertex count is negative".to_string(),
        },
        FormatError::UnsafePath { format: "3MF" },
        FormatError::TooLarge {
            bytes: 2_147_483_648,
            limit: 1_073_741_824,
        },
        FormatError::MemoryBudgetExceeded {
            estimated_bytes: 2_147_483_648,
            limit: 1_073_741_824,
        },
        FormatError::Unsupported,
        FormatError::Deferred {
            format: "3MF",
            reason: "this build has no 3MF reader".to_string(),
        },
        FormatError::Core(cause),
        FormatError::Io(std::io::Error::other("the source closed early")),
    ];
    for variant in &variants {
        assert!(!variant_name(variant).is_empty());
        let message = variant.to_string();
        assert!(!message.trim().is_empty(), "empty message for {variant:?}");
        assert!(
            !message.contains("occlu-") && !message.contains("occlu_"),
            "operator message names an internal crate: {message:?}"
        );
    }
}
