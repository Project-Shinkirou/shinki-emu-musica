use roukaku_core::Hash256;
use serde_json::{Value, json};
use shinki_emu_musica::{
    MusicaRuntimeError, MusicaTranslationTable, MusicaVm, MusicaVmEvent, MusicaWaitState,
    ScOpcodeCatalog, ScriptEncoding, embed_sc_localization, musica_display_hash,
    parse_sc_with_encoding,
};

fn embedded_vm(source: &[u8], names: &[(&[u8], &str)], dialogue: &[(&[u8], &str)]) -> MusicaVm {
    let records = |rows: &[(&[u8], &str)]| -> Vec<Value> {
        rows.iter()
            .map(|&(source, text)| {
                json!({
                    "source_hash": musica_display_hash(source),
                    "source_sha256": Hash256::from_sha256(source).to_hex(),
                    "text": text,
                })
            })
            .collect()
    };
    let document = json!({
        "version": 2,
        "source_encoding": "gbk",
        "hash_collision_policy": "first_record",
        "names": records(names),
        "dialogue": records(dialogue),
    });
    let table = MusicaTranslationTable::from_json(&serde_json::to_vec(&document).unwrap()).unwrap();
    let encoding = ScriptEncoding::Gbk;
    let (embedded, _) = embed_sc_localization(source, &table, encoding).unwrap();
    let script = parse_sc_with_encoding(&embedded, &ScOpcodeCatalog::observed_musica(), encoding)
        .unwrap();
    MusicaVm::new(
        "musica:/scr/test.sc".into(),
        Hash256::from_sha256(&embedded),
        script,
        0,
    )
    .unwrap()
}

#[track_caller]
fn input_message(vm: &mut MusicaVm) -> (String, Option<String>, String) {
    let tick = vm.state().fixed_tick + 1;
    let Some(MusicaVmEvent::Message {
        text,
        speaker,
        wait: MusicaWaitState::Input { token_id },
        ..
    }) = vm.step(tick).unwrap()
    else {
        panic!("expected a message that waits for input");
    };
    assert!(matches!(vm.step(tick + 1), Err(MusicaRuntimeError::Waiting)));
    (text, speaker, token_id)
}

#[test]
fn embedded_literal_escapes_and_choices_play_without_a_runtime_table() {
    let source =
        b".message 1  Speaker Hello\r\n.select First:done Second:done\r\n.label done\r\n.end\r\n";
    let mut vm = embedded_vm(
        source,
        &[(b"Speaker", "姓名"), (b"First", "选项: 一")],
        &[(b"Hello", r"译文\a\v")],
    );

    let (text, speaker, token) = input_message(&mut vm);
    assert_eq!(text, r"译文\a\v");
    assert_eq!(speaker.as_deref(), Some("姓名"));
    vm.resolve_wait(&token).unwrap();
    assert!(matches!(vm.step(2).unwrap(), Some(MusicaVmEvent::Choice)));
    let (choices, initial) = vm.choice_display().unwrap().unwrap();
    assert_eq!(choices, ["选项: 一", "Second"]);
    assert_eq!(initial, 0);
    assert!(vm.focus_choice(1).unwrap());
    assert_eq!(vm.choice_display().unwrap().unwrap().1, 1);
    assert!(vm.focus_choice(0).unwrap());
    assert_eq!(vm.choice_display().unwrap().unwrap().1, 0);
    vm.commit_choice().unwrap();
    assert!(vm.choice_display().unwrap().is_none());
    assert!(matches!(vm.step(3).unwrap(), Some(MusicaVmEvent::Terminal)));
}

#[test]
fn yorino_name_collision_uses_first_record_and_preserves_input_waits() {
    let source = b".message 1  \xd6\xd0 \xd6\xd0\r\n.message 2  \x02\x01 literal\r\n.end\r\n";
    let mut names = [(b"\xd6\xd0".as_slice(), "中文"); 44];
    // Distinct raw identities share a hash; the SC speaker matches the second identity.
    names[1] = (b"\x01\x84", "first-name");
    names[2] = (b"\x02\x01", "second-name");
    let mut vm = embedded_vm(source, &names, &[]);

    let (text, speaker, first_token) = input_message(&mut vm);
    assert_eq!(text, "中");
    assert_eq!(speaker.as_deref(), Some("中文"));
    vm.resolve_wait(&first_token).unwrap();

    let (text, speaker, second_token) = input_message(&mut vm);
    assert_eq!(text, "literal");
    assert_eq!(speaker.as_deref(), Some("first-name"));
    assert!(matches!(
        vm.resolve_wait(&first_token),
        Err(MusicaRuntimeError::Waiting)
    ));
    vm.resolve_wait(&second_token).unwrap();
    assert!(matches!(vm.step(3).unwrap(), Some(MusicaVmEvent::Terminal)));
}

#[test]
fn embedded_speakers_repeat_for_raw_and_already_localized_gbk_names() {
    let source = b".message 1  speaker Original\n\
                   .message 2  raw\x81\x40 Original\n\
                   .message 3  \xb9\xab\xbf\xaa Original\n\
                   .message 4  \xc3\xfb\xd7\xd6 Original\n\
                   .end\n";
    let names: &[(&[u8], &str)] = &[
        (b"speaker", "公开"),
        (b"\xb9\xab\xbf\xaa", "公开"),
        (b"raw\x81\x40", "名字"),
        (b"\xc3\xfb\xd7\xd6", "名字"),
    ];
    let mut vm = embedded_vm(source, names, &[]);

    for expected in ["公开", "名字", "公开", "名字"] {
        let (text, speaker, token) = input_message(&mut vm);
        assert_eq!(text, "Original");
        assert_eq!(speaker.as_deref(), Some(expected));
        vm.resolve_wait(&token).unwrap();
    }
    assert!(matches!(vm.step(5).unwrap(), Some(MusicaVmEvent::Terminal)));
}
