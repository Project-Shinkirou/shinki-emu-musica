use roukaku_core::Hash256;
use serde_json::json;
use shinki_emu_abi as abi;
use shinki_emu_musica::{musica_display_hash, musica_query};
use std::ffi::c_void;

unsafe extern "C" fn collect(context: *mut c_void, bytes: abi::Bytes) -> abi::Status {
    let bytes = match unsafe { bytes.as_slice(256) } {
        Ok(bytes) => bytes,
        Err(status) => return status,
    };
    unsafe { &mut *context.cast::<Vec<u8>>() }.extend_from_slice(bytes);
    abi::OK
}

unsafe extern "C" fn reject(_: *mut c_void, _: abi::Bytes) -> abi::Status {
    abi::CAPACITY
}

#[test]
fn localize_script_rewrites_display_bytes_and_reports_failures() {
    let mut api = std::ptr::null();
    assert_eq!(unsafe { musica_query(abi::ABI_VERSION, &mut api) }, abi::OK);
    let query = unsafe { api.as_ref() }.unwrap().extension.unwrap();
    let mut extension = std::ptr::null();
    assert_eq!(
        unsafe {
            query(
                abi::Bytes::from_static(abi::PATCH_TRANSFORM_EXTENSION),
                abi::PATCH_TRANSFORM_VERSION,
                &mut extension,
            )
        },
        abi::OK
    );
    let transform = unsafe { extension.cast::<abi::PatchTransformV1>().as_ref() }
        .unwrap()
        .transform
        .unwrap();

    let source = b".message 1  Speaker Hello\r\n.end\r\n";
    let mut parameters = json!({
        "encoding": "gbk",
        "translation_table": {
            "version": 2,
            "source_encoding": "gbk",
            "hash_collision_policy": "first_record",
            "names": [],
            "dialogue": [{
                "source_hash": musica_display_hash(b"Hello"),
                "source_sha256": Hash256::from_sha256(b"Hello").to_hex(),
                "text": "译文"
            }]
        }
    });
    let invoke = |parameters: &[u8], output: &mut Vec<u8>, write: abi::PatchWrite| unsafe {
        transform(
            abi::Bytes::from_static(b"localize-script-v1"),
            abi::Bytes::new(source),
            abi::Bytes::new(parameters),
            std::ptr::from_mut(output).cast(),
            Some(write),
            std::ptr::null_mut(),
        )
    };

    let mut output = Vec::new();
    let valid = serde_json::to_vec(&parameters).unwrap();
    assert_eq!(invoke(&valid, &mut output, collect), abi::OK);
    assert_eq!(
        output.as_slice(),
        b".message 1  Speaker \\u{8bd1}\\u{6587}\r\n.end\r\n"
    );

    output.clear();
    parameters["translation_table"]["version"] = json!(1);
    let invalid = serde_json::to_vec(&parameters).unwrap();
    assert_eq!(invoke(&invalid, &mut output, collect), abi::INVALID_ARGUMENT);
    assert!(output.is_empty());
    assert_eq!(invoke(&valid, &mut output, reject), abi::CAPACITY);
}
