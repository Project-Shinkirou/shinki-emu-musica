use super::*;

#[test]
fn unrecognized_movie_is_unsupported_and_session_can_close() {
    let _session = PROVIDER_SESSION.lock();
    let root = tempfile::tempdir().unwrap();
    fixture::game(root.path(), b".movie 1 broken.mp4 1280 720 t\r\n.end\r\n");
    fixture::asset(root.path(), "mov", "broken.mp4", b"not a movie");
    let mut provider = fixture::provider();
    let mut opened = provider
        .open(request(root.path(), Sink::default()))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline);
        if let Err(error) = opened.session.advance(16_666_667, &[]) {
            assert_eq!(error.code.as_str(), "SHINKI_EMU_VIDEO_UNSUPPORTED");
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    opened.session.close().unwrap();
}
