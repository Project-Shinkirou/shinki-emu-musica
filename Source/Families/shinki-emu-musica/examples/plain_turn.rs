//! Plain authored script, real parser and VM. No player or asset mounting.
#[path = "../src/scene/cpu.rs"]
mod cpu;
use roukaku_core::Hash256;
use roukaku_media_core::SceneCommand;
use shinki_emu_musica::MusicaTextRenderer;
use shinki_emu_musica::{MusicaVm, MusicaVmEvent, MusicaWaitState, ScOpcodeCatalog, parse_sc};

const SOURCE: &[u8] = b".message 1  Guide Choose a trail\r\n.select Hill:hill Lake:lake\r\n.label hill\r\n.message 2  Guide Summit\r\n.end\r\n.label lake\r\n.message 3  Guide Shore\r\n.end\r\n";

fn present(output: &mut cpu::SceneOutput, sequence: u64, commands: Vec<SceneCommand>) {
    let (width, height) = (1280, 720);
    let frame = roukaku_platform::SceneFrame {
        sequence,
        width,
        height,
        clear_rgba: [0, 0, 0, 255],
        commands,
        semantics: None,
    };
    let pixels = output
        .submit(&frame, shinki_emu_abi::Extent { width, height })
        .unwrap()
        .unwrap();
    assert_eq!(pixels.len(), 1280 * 720 * 4);
    let lit = pixels.chunks_exact(4).filter(|p| p[0] != 0).count();
    assert!(lit > 0);
    println!("Frame {sequence} contains {lit} lit pixels");
}
fn message(
    output: &mut cpu::SceneOutput,
    renderer: &mut MusicaTextRenderer,
    vm: &mut MusicaVm,
    tick: u64,
    expected: &str,
) {
    let Some(MusicaVmEvent::Message {
        text,
        speaker,
        wait: MusicaWaitState::Input { token_id },
        ..
    }) = vm.step(tick).expect("step message")
    else {
        panic!("expected message and input wait")
    };
    assert_eq!(speaker.as_deref(), Some("Guide"));
    assert_eq!(text, expected);
    let draw = renderer
        .commands(Some((&text, speaker.as_deref())), None)
        .expect("render text");
    assert!(!draw.is_empty());
    if tick == 1 {
        let pixels: u64 = draw
            .iter()
            .map(|cmd| match cmd {
                SceneCommand::UploadGlyph { glyph, .. } => {
                    u64::from(glyph.width) * u64::from(glyph.height)
                }
                _ => 0,
            })
            .sum();
        assert!(pixels > 0);
        println!("First message uploaded {pixels} glyph pixels");
    }
    present(output, tick, draw);
    vm.resolve_wait(&token_id).expect("advance message");
}

fn main() {
    for (direction, expected) in [(0, "Summit"), (1, "Shore")] {
        let mut output = cpu::SceneOutput::default();
        let script =
            parse_sc(SOURCE, &ScOpcodeCatalog::observed_musica()).expect("parse plain script");
        let mut renderer = MusicaTextRenderer::new(script.encoding).expect("create text renderer");
        let mut vm = MusicaVm::new(
            "musica:/scr/trail.sc".into(),
            Hash256::from_sha256(SOURCE),
            script,
            1,
        )
        .expect("create VM");
        message(&mut output, &mut renderer, &mut vm, 1, "Choose a trail");
        assert_eq!(vm.step(2).unwrap(), Some(MusicaVmEvent::Choice));
        if direction != 0 {
            vm.move_choice(direction).unwrap();
        }
        let (labels, selected) = vm.choice_display().unwrap().unwrap();
        assert_eq!(selected, direction as u32);
        assert_eq!(labels, ["Hill", "Lake"]);
        present(
            &mut output,
            2,
            renderer.commands(None, Some((&labels, selected))).unwrap(),
        );
        vm.commit_choice().unwrap();
        message(&mut output, &mut renderer, &mut vm, 3, expected);
        assert_eq!(vm.step(4).unwrap(), Some(MusicaVmEvent::Terminal));
        println!("Musica VM branch {direction} reached {expected} and ended");
    }
}
