use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const COMMAND_DEADLINE: Duration = Duration::from_secs(2);

struct TestMedia(PathBuf);

impl TestMedia {
    fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "rex-mpv-test-{}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => panic!("create {}: {err}", path.display()),
            }
        }
    }

    fn generate(&self, name: &str, dimensions: &str) -> PathBuf {
        let default_ffmpeg =
            Path::new(r"C:\apps\ffmpeg-master-latest-win64-gpl-shared\bin\ffmpeg.exe");
        let ffmpeg = std::env::var_os("REX_TEST_FFMPEG")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                if default_ffmpeg.is_file() {
                    default_ffmpeg.into()
                } else {
                    "ffmpeg".into()
                }
            });
        let path = self.0.join(name);
        let output = Command::new(ffmpeg)
            .args(["-nostdin", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc2=size={dimensions}:rate=25"))
            .args([
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000",
                "-t",
                "1",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-movflags",
                "+faststart",
            ])
            .arg(&path)
            .output()
            .expect("run FFmpeg (in PATH or configured via REX_TEST_FFMPEG)");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        path
    }
}

impl Drop for TestMedia {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.0) {
            eprintln!("could not remove test media {}: {err}", self.0.display());
        }
    }
}

fn start_actor() -> MpvActorHandle {
    start_actor_with_lifecycle().0
}

fn start_actor_with_lifecycle() -> (MpvActorHandle, tokio::sync::mpsc::Receiver<PlayerLifecycle>) {
    if let Ok(filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        let _ = tracing_subscriber::fmt()
            .with_test_writer()
            .with_env_filter(filter)
            .try_init();
    }
    let (tx, rx) = tokio::sync::mpsc::channel(128);
    let actor = MpvActorHandle::spawn(
        0,
        None,
        Arc::new(EventBroadcaster::default()),
        Arc::new(|_| {}),
        Some(tx),
    )
    .expect("load the bundled DLL and initialize the headless actor");
    (actor, rx)
}

#[test]
fn real_mpv_ffi_properties_and_end_file_stop() {
    struct HandleGuard(&'static MpvApi, *mut MpvHandle);

    impl Drop for HandleGuard {
        fn drop(&mut self) {
            unsafe { self.0.terminate_destroy(self.1) };
        }
    }

    let media = TestMedia::new();
    let path = media.generate("ffi.mp4", "96x64");
    let api = MpvApi::load(None).unwrap();
    let handle = api.create().unwrap();
    let _handle_guard = HandleGuard(api, handle);
    configure_and_initialize(api, handle, 0).unwrap();

    let mpv = MpvProperties::new(api, handle);
    let mut tracks = SessionTracker::default();
    tracks.update_track_list(Some(serde_json::json!([
        {"id": 2, "type": "sub", "codec": "ass"},
        {"id": 4, "type": "sub", "codec": "dvd_subtitle"},
        {"id": 9, "type": "sub", "codec": "hdmv_pgs_subtitle"}
    ])));
    for (primary, code) in [
        (9, "player.dualImageSubConflict"),
        (2, "player.secondaryImageSubUnsupported"),
    ] {
        let error = tracks
            .set_tracks(
                &mpv,
                TrackPatch {
                    primary: TrackChoice::Id(primary),
                    secondary: TrackChoice::Id(4),
                    ..Default::default()
                },
            )
            .unwrap_err();
        assert_eq!(error.code, code);
    }

    let mut prefs = PlayerRuntimePrefs::default();
    prefs.session_patch(BTreeMap::from([
        ("subtitle.imageScale".into(), serde_json::json!(1.75)),
        ("subtitle.hdrSubtitlePeakNits".into(), serde_json::json!(300)),
    ]));
    let number = |name| mpv.value(name).and_then(|value| value.as_f64()).unwrap();
    let font_size = number("sub-font-size");
    for (id, scale) in [(9, 1.75), (2, 1.0)] {
        tracks.observe_track_slot(1, Some(&id.to_string()));
        prefs.apply("subtitle.imageScale", &mpv, &mut tracks.snapshot);
        assert_eq!(number("sub-scale"), scale);
        assert_eq!(number("secondary-sub-scale"), 1.0);
        assert_eq!(number("sub-font-size"), font_size);
    }
    let target_peak = mpv.value("target-peak").unwrap();
    prefs.apply("subtitle.hdrSubtitlePeakNits", &mpv, &mut tracks.snapshot);
    assert_eq!(number("sub-hdr-peak"), 300.0);
    assert_eq!(mpv.value("target-peak"), Some(target_peak));

    let validated = validate_media_target(path.to_str().unwrap(), &MediaOrigin::UserProvided).unwrap();
    let entry_id = unsafe {
        api.loadfile(
            handle,
            &validated,
            None,
            None,
            &[],
            None,
            &[],
            ReferencePolicy::AllowAll,
        )
    }
    .unwrap();
    let deadline = Instant::now() + COMMAND_DEADLINE;
    let mut file_loaded = false;
    loop {
        assert!(Instant::now() < deadline, "mpv did not start playback");
        let event = unsafe { &*api.wait_event(handle, 0.05) };
        if event.event_id == MPV_EVENT_FILE_LOADED {
            file_loaded = true;
        }
        if event.event_id == MPV_EVENT_PLAYBACK_RESTART {
            assert!(file_loaded);
            break;
        }
    }
    let get = |name| {
        unsafe { api.get_property_node_json(handle, name) }
            .unwrap()
            .unwrap()
    };
    assert!((get("duration").as_f64().unwrap() - 1.0).abs() < 0.1);
    let video = get("video-params");
    assert_eq!(video["w"].as_u64(), Some(96));
    assert_eq!(video["h"].as_u64(), Some(64));
    let audio = get("audio-params");
    assert_eq!(audio["samplerate"].as_u64(), Some(48_000));
    assert_eq!(audio["channel-count"].as_u64(), Some(1));
    let tracks = get("track-list");
    for (kind, codec) in [("video", "h264"), ("audio", "aac")] {
        assert!(tracks
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["type"] == kind && t["codec"] == codec));
    }

    unsafe { api.command(handle, &["stop"]) }.unwrap();
    let deadline = Instant::now() + COMMAND_DEADLINE;
    loop {
        assert!(
            Instant::now() < deadline,
            "mpv did not report END_FILE for stop"
        );
        let event = unsafe { &*api.wait_event(handle, 0.05) };
        if event.event_id == MPV_EVENT_END_FILE {
            let end = unsafe { &*event.data.cast::<MpvEventEndFile>() };
            assert_eq!(end.playlist_entry_id, entry_id);
            assert_eq!(end.reason, MPV_END_FILE_REASON_STOP);
            assert_eq!(end.error, 0);
            break;
        }
    }
}

fn load_with_origin(
    source: impl Into<String>,
    origin: MediaOrigin,
    user_agent: Option<&str>,
    referrer: Option<&str>,
    headers: &[(&str, &str)],
    reply: oneshot::Sender<Result<PlayerSnapshot, String>>,
) -> ActorCommand {
    ActorCommand::LoadMedia {
        options: Default::default(),
        url: source.into(),
        origin,
        title: None,
        user_agent: user_agent.map(str::to_owned),
        referrer: referrer.map(str::to_owned),
        headers: headers.iter().map(|&(k, v)| (k.into(), v.into())).collect(),
        start_secs: None,
        sub_files: Vec::new(),
        reply,
    }
}

fn load(
    source: impl Into<String>,
    user_agent: Option<&str>,
    referrer: Option<&str>,
    headers: &[(&str, &str)],
    reply: oneshot::Sender<Result<PlayerSnapshot, String>>,
) -> ActorCommand {
    load_with_origin(
        source,
        MediaOrigin::UserProvided,
        user_agent,
        referrer,
        headers,
        reply,
    )
}

async fn wait_for(
    client: &MpvActorClient,
    description: &str,
    predicate: impl Fn(&PlayerSnapshot) -> bool,
) -> PlayerSnapshot {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let state = client
            .request(|reply| ActorCommand::GetSnapshot { reply })
            .await
            .unwrap();
        assert!(state.error.is_none(), "{description}: {state:#?}");
        if predicate(&state) {
            return state;
        }
        assert!(Instant::now() < deadline, "{description}: {state:#?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn shutdown(mut actor: MpvActorHandle) {
    let (terminated, ack) = oneshot::channel();
    let started = Instant::now();
    actor
        .client
        .send(ActorCommand::Shutdown { terminated })
        .unwrap();
    tokio::time::timeout(COMMAND_DEADLINE, ack)
        .await
        .expect("mpv_terminate_destroy exceeded 2 seconds")
        .expect("actor dropped termination acknowledgment");
    let thread = actor._thread.take().unwrap();
    while !thread.is_finished() {
        assert!(
            started.elapsed() < COMMAND_DEADLINE,
            "actor thread did not exit"
        );
        tokio::task::yield_now().await;
    }
    thread.join().expect("actor thread panicked");
    assert!(started.elapsed() < COMMAND_DEADLINE);
}

#[tokio::test]
async fn phase5_real_mpv_reads_technical_metadata_and_rejects_stale_commands() {
    let media = TestMedia::new();
    let path = media.generate("phase5.mp4", "320x180");
    let subtitle = media.0.join("chosen.srt");
    fs::write(&subtitle, "1\n00:00:00,000 --> 00:00:00,900\nHello\n").unwrap();
    let subtitle = fs::canonicalize(subtitle).unwrap();
    let actor = start_actor();
    let result = actor
        .client
        .request(|reply| load(path.to_string_lossy(), None, None, &[], reply))
        .await
        .unwrap()
        .unwrap();
    let gen = result.generation;
    let snapshot = wait_for(&actor.client, "technical metadata", |snapshot| {
        snapshot.media_spec.as_ref().is_some_and(|spec| {
            spec.width == Some(320) && spec.fps.is_some() && spec.audio_sample_rate == Some(48000)
        })
    })
    .await;
    let spec = snapshot.media_spec.unwrap();
    assert_eq!(spec.container.as_deref(), Some("MP4"));
    assert!((spec.fps.unwrap() - 25.0).abs() < 0.1);
    assert!(spec.audio_channel_layout.is_some());
    assert!(!spec.hdr_output_active);
    let stale = actor
        .client
        .request(|reply| ActorCommand::SetAudioDelay {
            expected_gen: gen + 1,
            delay: 1.0,
            reply,
        })
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(stale.code, "player.staleGeneration");
    let result = actor
        .client
        .request(|reply| ActorCommand::SetAudioDelay {
            expected_gen: gen,
            delay: -0.25,
            reply,
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.audio_delay_sec, -0.25);
    let origin = MediaOrigin::UserExternalSubtitle {
        canonical_path: subtitle.clone(),
    };
    assert!(validate_media_target(subtitle.to_str().unwrap(), &origin).is_ok());
    assert!(validate_media_target(path.to_str().unwrap(), &origin).is_err());
    let stale = actor
        .client
        .request(|reply| ActorCommand::AddSubtitle {
            expected_gen: gen + 1,
            path: subtitle.to_string_lossy().into_owned(),
            origin,
            title: None,
            lang: None,
            select_primary: true,
            reply,
        })
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(stale.code, "player.staleGeneration");
    shutdown(actor).await;
}

#[tokio::test]
async fn real_mpv_add_subtitle_refreshes_the_snapshot_before_replying() {
    let media = TestMedia::new();
    let path = media.generate("subtitle-attachment.mp4", "96x64");
    let subtitle = media.0.join("chosen.srt");
    fs::write(&subtitle, "1\n00:00:00,000 --> 00:00:00,900\nHello\n").unwrap();
    let subtitle = fs::canonicalize(subtitle).unwrap();
    let actor = start_actor();
    let started = actor
        .client
        .request(|reply| load(path.to_string_lossy(), None, None, &[], reply))
        .await
        .unwrap()
        .unwrap();
    let before = wait_for(&actor.client, "audio track available", |snapshot| {
        snapshot.selected_tracks.audio_id.is_some()
    })
    .await;
    let added = actor
        .client
        .request(|reply| ActorCommand::AddSubtitle {
            expected_gen: started.generation,
            path: subtitle.to_string_lossy().into_owned(),
            origin: MediaOrigin::UserExternalSubtitle {
                canonical_path: subtitle.clone(),
            },
            title: Some("Chosen subtitle".to_string()),
            lang: Some("en".to_string()),
            select_primary: true,
            reply,
        })
        .await
        .unwrap()
        .unwrap();
    let immediate = actor
        .client
        .request(|reply| ActorCommand::GetSnapshot { reply })
        .await
        .unwrap();
    for snapshot in [&added.snapshot, &immediate] {
        assert_eq!(
            snapshot.selected_tracks.primary_subtitle_id,
            Some(added.track_id)
        );
        assert_eq!(snapshot.selected_tracks.secondary_subtitle_id, None);
        assert_eq!(
            snapshot.selected_tracks.audio_id,
            before.selected_tracks.audio_id
        );
        assert!(snapshot
            .tracks
            .iter()
            .any(|track| track.id == added.track_id
                && track.is_external
                && track.kind == "subtitle"
                && track.title.as_deref() == Some("Chosen subtitle")));
    }
    shutdown(actor).await;
}

#[tokio::test]
async fn real_mpv_shutdown_cancels_a_stalled_http_open() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{port}/v1/s/stalled_token/stalled.mp4");
    let actor = start_actor();
    actor
        .client
        .request(|reply| {
            load_with_origin(url, MediaOrigin::LocalProxy { port }, None, None, &[], reply)
        })
        .await
        .unwrap()
        .unwrap();

    let deadline = Instant::now() + COMMAND_DEADLINE;
    let mut stalled_socket = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < deadline,
                    "mpv did not connect to the stalled origin"
                );
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            Err(err) => panic!("accept stalled connection: {err}"),
        }
    };
    let (request, _) = read_http_request(&mut stalled_socket).unwrap();
    assert!(request.starts_with("GET /v1/s/stalled_token/stalled.mp4 "));
    // Leave the socket open and the HTTP request unanswered through actor termination.
    shutdown(actor).await;
    drop(stalled_socket);
}

#[tokio::test]
async fn real_mpv_plays_seeks_and_loads_subtitles_through_revocable_loopback() {
    use crate::sources::{proxy::LoopbackProxy, smb::AuthorizedFile};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

    let media = TestMedia::new();
    let video = media.generate("loopback.mp4", "96x64");
    let subtitle = media.0.join("loopback.srt");
    fs::write(
        &subtitle,
        "1\n00:00:00,000 --> 00:00:00,900\nRex proxy integration\n",
    )
    .unwrap();
    // A trailing MP4 free atom keeps a separate Range request on this same
    // lease in flight without making the decoded media larger.
    const FREE_ATOM_SIZE: u32 = 32 * 1024 * 1024;
    let mut output = fs::OpenOptions::new().write(true).open(&video).unwrap();
    let original_len = output.metadata().unwrap().len();
    io::Seek::seek(&mut output, io::SeekFrom::End(0)).unwrap();
    output.write_all(&FREE_ATOM_SIZE.to_be_bytes()).unwrap();
    output.write_all(b"free").unwrap();
    output.set_len(original_len + u64::from(FREE_ATOM_SIZE)).unwrap();
    drop(output);

    let proxy = LoopbackProxy::new();
    let session_id = "real-mpv-proxy";
    let (token, video_url) = proxy
        .create_lease(
            AuthorizedFile::for_test_local_file(video, "video/mp4"),
            session_id.into(),
        )
        .await
        .unwrap();
    let (_, subtitle_url) = proxy
        .create_lease(
            AuthorizedFile::for_test_local_file(subtitle, "application/x-subrip"),
            session_id.into(),
        )
        .await
        .unwrap();
    let port = proxy.port().unwrap();

    let actor = start_actor();
    let client = &actor.client;
    let first = client
        .request(|reply| ActorCommand::LoadMedia {
            options: Default::default(),
            url: video_url,
            origin: MediaOrigin::LocalProxy { port },
            title: None,
            user_agent: None,
            referrer: None,
            headers: Vec::new(),
            start_secs: None,
            sub_files: vec![(subtitle_url, MediaOrigin::LocalProxy { port })],
            reply,
        })
        .await
        .unwrap()
        .unwrap();
    proxy.bind_generation(session_id, first.generation);
    let gen = Some(first.generation);
    wait_for(client, "loopback MP4 and external subtitle", |s| {
        s.duration > 0.8
            && s.tracks.iter().any(|track| track.kind == "video")
            && s.tracks.iter().any(|track| track.kind == "subtitle" && track.is_external)
    })
    .await;
    client
        .request(|reply| ActorCommand::TogglePause { expected_gen: gen, reply })
        .await
        .unwrap()
        .unwrap();
    client
        .request(|reply| ActorCommand::Seek { expected_gen: gen, position: 0.52, reply })
        .await
        .unwrap()
        .unwrap();
    let sought = wait_for(client, "seek through loopback", |s| {
        s.paused && (s.position - 0.52).abs() < 0.15
    })
    .await;
    assert!(!sought.source_url.unwrap_or_default().contains(&token));

    let mut live = tokio::io::BufReader::new(
        tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.unwrap(),
    );
    let request = format!(
        "GET /v1/s/{token}/loopback.mp4 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes={original_len}-\r\nConnection: close\r\n\r\n"
    );
    live.get_mut().write_all(request.as_bytes()).await.unwrap();
    tokio::time::timeout(COMMAND_DEADLINE, async {
        let mut line = String::new();
        live.read_line(&mut line).await.unwrap();
        assert!(line.starts_with("HTTP/1.1 206"));
        loop {
            line.clear();
            assert_ne!(live.read_line(&mut line).await.unwrap(), 0);
            if line == "\r\n" {
                break;
            }
        }
        let mut header = [0; 8];
        live.read_exact(&mut header).await.unwrap();
        assert_eq!(&header[4..], b"free");
    })
    .await
    .unwrap();

    assert_eq!(proxy.revoke_session(session_id), 2);
    let mut remaining = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(1), live.read_to_end(&mut remaining))
        .await
        .expect("active Range socket must disconnect within 1s");
    assert!(remaining.len() < FREE_ATOM_SIZE as usize - 8);
    tokio::time::timeout(
        Duration::from_secs(1),
        client.request(|reply| ActorCommand::Stop { reply: Some(reply) }),
    )
    .await
    .expect("mpv stop after lease revocation")
    .unwrap()
    .unwrap();
    wait_for(client, "mpv stopped", |s| s.phase == PlayerPhase::Idle).await;
    shutdown(actor).await;
    proxy.shutdown();
}

async fn wait_for_av(
    client: &MpvActorClient,
    generation: u64,
    width: u32,
    height: u32,
) -> PlayerSnapshot {
    let state = wait_for(
        client,
        "file-loaded and decoded video/audio metadata",
        |state| {
            state.generation == generation
                && state.phase != PlayerPhase::Loading
                && state.duration > 0.9
                && state.media_spec.as_ref().is_some_and(|spec| {
                    spec.width == Some(width)
                        && spec.height == Some(height)
                        && spec.video_codec.as_deref() == Some("H.264")
                        && spec.audio_codec.as_deref() == Some("AAC")
                        && spec.audio_channels.is_some()
                })
        },
    )
    .await;
    assert!((state.duration - 1.0).abs() < 0.1);
    assert_eq!(state.current_vo.as_deref(), Some("null"));
    assert!(state
        .tracks
        .iter()
        .any(|t| t.kind == "video" && t.codec.as_deref() == Some("h264")));
    assert!(state
        .tracks
        .iter()
        .any(|t| t.kind == "audio" && t.codec.as_deref() == Some("aac")));
    assert!(state.selected_tracks.video_id.is_some());
    assert!(state.selected_tracks.audio_id.is_some());
    state
}

#[tokio::test]
async fn real_mpv_local_playback_controls_and_rapid_replacement() {
    let media = TestMedia::new();
    let plain = media.generate("plain.mp4", "96x64");
    let unicode = media.generate("播放 测试 🎬, %#.mp4", "128x72");
    let plain = plain.to_str().unwrap();
    let unicode = unicode.to_str().unwrap();
    let actor = start_actor();
    let client = &actor.client;

    let first = client
        .request(|reply| load(plain, None, None, &[], reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.generation, 1);
    wait_for_av(client, first.generation, 96, 64).await;
    let gen = Some(first.generation);

    client
        .request(|reply| ActorCommand::TogglePause {
            expected_gen: gen,
            reply,
        })
        .await
        .unwrap()
        .unwrap();
    wait_for(client, "paused", |s| {
        s.phase == PlayerPhase::Paused && s.paused
    })
    .await;
    client
        .request(|reply| ActorCommand::Seek {
            expected_gen: gen,
            position: 0.52,
            reply,
        })
        .await
        .unwrap()
        .unwrap();
    client
        .request(|reply| ActorCommand::SetRate {
            expected_gen: gen,
            rate: 1.5,
            reply,
        })
        .await
        .unwrap()
        .unwrap();
    client
        .request(|reply| ActorCommand::SetVolume {
            expected_gen: gen,
            volume: 37,
            reply,
        })
        .await
        .unwrap()
        .unwrap();
    client
        .request(|reply| ActorCommand::TogglePause {
            expected_gen: gen,
            reply,
        })
        .await
        .unwrap()
        .unwrap();
    wait_for(client, "playback advances from the requested seek", |s| {
        !s.paused && s.position > 0.56 && (s.rate - 1.5).abs() < 0.001 && s.volume == 37
    })
    .await;

    let second = client
        .request(|reply| load(unicode, None, None, &[], reply))
        .await
        .unwrap()
        .unwrap();
    wait_for_av(client, second.generation, 128, 72).await;
    assert_eq!(second.source_url.as_deref(), Some(unicode));

    let started = Instant::now();
    let mut replies = Vec::new();
    for i in 0..20 {
        let (tx, rx) = oneshot::channel();
        let path = if i % 2 == 0 { plain } else { unicode };
        client.send(load(path, None, None, &[], tx)).unwrap();
        replies.push(rx);
    }
    let mut latest_gen = second.generation;
    for reply in replies {
        let state = tokio::time::timeout(COMMAND_DEADLINE, reply)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        latest_gen += 1;
        assert_eq!(state.generation, latest_gen);
        assert!(state.error.is_none());
    }
    assert!(started.elapsed() < COMMAND_DEADLINE);
    let newest = wait_for_av(client, latest_gen, 128, 72).await;
    assert_eq!(newest.source_url.as_deref(), Some(unicode));
    let stale = client
        .request(|reply| ActorCommand::SetVolume {
            expected_gen: gen,
            volume: 0,
            reply,
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stale.generation, latest_gen);
    assert_eq!(stale.volume, 37);
    let (seek_tx, seek_rx) = oneshot::channel();
    client
        .send(ActorCommand::Seek {
            expected_gen: Some(latest_gen),
            position: 0.24,
            reply: seek_tx,
        })
        .unwrap();
    let stopped = client
        .request(|reply| ActorCommand::Stop { reply: Some(reply) })
        .await
        .unwrap()
        .unwrap();
    seek_rx.await.unwrap().unwrap();
    assert_eq!(stopped.phase, PlayerPhase::Idle);
    assert!(stopped.media_spec.is_none());
    assert!(stopped.error.is_none());
    let restarted = client
        .request(|reply| load(plain, None, None, &[], reply))
        .await
        .unwrap()
        .unwrap();
    wait_for_av(client, restarted.generation, 96, 64).await;
    shutdown(actor).await;
}

type HttpHeaders = BTreeMap<String, String>;

struct HttpOrigin {
    port: u16,
    requests: Receiver<HttpHeaders>,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl HttpOrigin {
    fn new(body: Vec<u8>) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (requests_tx, requests) = unbounded();
        let stopping = Arc::new(AtomicBool::new(false));
        let stopping_thread = stopping.clone();
        let thread = thread::spawn(move || {
            while !stopping_thread.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut socket, _)) => {
                        if let Ok((request, headers)) = read_http_request(&mut socket) {
                            let _ = respond(&mut socket, &request, &headers, &body);
                            let _ = requests_tx.send(headers);
                        }
                    }
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(err) => panic!("accept HTTP request: {err}"),
                }
            }
        });
        Self {
            port,
            requests,
            stopping,
            thread: Some(thread),
        }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/v1/s/test_token_43chars_01234567890123456789012/test.mp4", self.port)
    }

    fn origin(&self) -> MediaOrigin {
        MediaOrigin::LocalProxy { port: self.port }
    }

    fn assert_headers(&self, check: impl Fn(&HttpHeaders)) {
        check(
            &self
                .requests
                .recv_timeout(COMMAND_DEADLINE)
                .expect("mpv made no HTTP request"),
        );
        for headers in self.requests.try_iter() {
            check(&headers);
        }
    }
}

impl Drop for HttpOrigin {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap();
    }
}

fn read_http_request(socket: &mut TcpStream) -> io::Result<(String, HttpHeaders)> {
    // Windows accepted sockets can inherit nonblocking mode from the listener.
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(COMMAND_DEADLINE))?;
    socket.set_write_timeout(Some(COMMAND_DEADLINE))?;
    let mut reader = BufReader::new(socket);
    let mut request = String::new();
    if reader.read_line(&mut request)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let mut headers = BTreeMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if line == "\r\n" {
            return Ok((request, headers));
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
        }
    }
}

fn respond(
    socket: &mut TcpStream,
    request: &str,
    headers: &HttpHeaders,
    body: &[u8],
) -> io::Result<()> {
    let offset = headers
        .get("range")
        .and_then(|s| s.strip_prefix("bytes="))
        .and_then(|s| s.split_once('-'))
        .and_then(|(offset, _)| offset.parse::<usize>().ok());
    let start = offset.unwrap_or(0);
    if start >= body.len() {
        return write!(socket, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", body.len());
    }
    if offset.is_some() {
        write!(
            socket,
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\n",
            start,
            body.len() - 1,
            body.len()
        )?;
    } else {
        write!(socket, "HTTP/1.1 200 OK\r\n")?;
    }
    write!(socket, "Content-Length: {}\r\nContent-Type: video/mp4\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n", body.len() - start)?;
    if !request.starts_with("HEAD ") {
        socket.write_all(&body[start..])?;
    }
    Ok(())
}

#[tokio::test]
async fn real_mpv_http_headers_follow_each_source_and_reset() {
    let media = TestMedia::new();
    let body = fs::read(media.generate("http.mp4", "96x64")).unwrap();
    let first = HttpOrigin::new(body.clone());
    let second = HttpOrigin::new(body.clone());
    let clean = HttpOrigin::new(body);
    let actor = start_actor();
    let client = &actor.client;
    let first_state = client
        .request(|reply| {
            load_with_origin(
                first.url(),
                first.origin(),
                Some("Rex-Test-A"),
                Some("http://example.test/a"),
                &[("Cookie", "sid=one, theme=dark\\"), ("X-Source-A", "alpha")],
                reply,
            )
        })
        .await
        .unwrap()
        .unwrap();
    // B6: Verify PlayerSnapshot.source_url redacts the loopback proxy token!
    assert!(
        first_state
            .source_url
            .as_deref()
            .is_some_and(|u| u.contains("/v1/s/[REDACTED]/test.mp4")),
        "source_url must redact proxy token: {:?}",
        first_state.source_url
    );
    wait_for_av(client, first_state.generation, 96, 64).await;
    let second_state = client
        .request(|reply| {
            load_with_origin(
                second.url(),
                second.origin(),
                Some("Rex-Test-B"),
                Some("http://example.test/b"),
                &[("Authorization", "Bearer second"), ("X-Source-B", "beta")],
                reply,
            )
        })
        .await
        .unwrap()
        .unwrap();
    wait_for_av(client, second_state.generation, 96, 64).await;
    let (first_tx, first_rx) = oneshot::channel();
    let (second_tx, second_rx) = oneshot::channel();
    client
        .send(load_with_origin(
            first.url(),
            first.origin(),
            Some("Rex-Test-A"),
            Some("http://example.test/a"),
            &[("Cookie", "sid=one, theme=dark\\"), ("X-Source-A", "alpha")],
            first_tx,
        ))
        .unwrap();
    client
        .send(load_with_origin(
            second.url(),
            second.origin(),
            Some("Rex-Test-B"),
            Some("http://example.test/b"),
            &[("Authorization", "Bearer second"), ("X-Source-B", "beta")],
            second_tx,
        ))
        .unwrap();
    let first_replacement = tokio::time::timeout(COMMAND_DEADLINE, first_rx)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let second_replacement = tokio::time::timeout(COMMAND_DEADLINE, second_rx)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        second_replacement.generation,
        first_replacement.generation + 1
    );
    wait_for_av(client, second_replacement.generation, 96, 64).await;
    client
        .request(|reply| ActorCommand::Stop { reply: Some(reply) })
        .await
        .unwrap()
        .unwrap();
    let clean_state = client
        .request(|reply| load_with_origin(clean.url(), clean.origin(), None, None, &[], reply))
        .await
        .unwrap()
        .unwrap();
    wait_for_av(client, clean_state.generation, 96, 64).await;
    let cache = wait_for(client, "HTTP demuxer seekable range", |state| {
        state.generation == clean_state.generation && !state.seekable_ranges.is_empty()
    })
    .await;
    assert!(cache.seekable_ranges.iter().all(|r| r.end >= r.start));
    shutdown(actor).await;

    let header = |headers: &HttpHeaders, key: &str, expected: Option<&str>| {
        assert_eq!(
            headers.get(key).map(String::as_str),
            expected,
            "{headers:?}"
        );
    };
    first.assert_headers(|h| {
        header(h, "user-agent", Some("Rex-Test-A"));
        header(h, "referer", Some("http://example.test/a"));
        header(h, "cookie", Some("sid=one, theme=dark\\"));
        header(h, "x-source-a", Some("alpha"));
        header(h, "authorization", None);
        header(h, "x-source-b", None);
    });
    second.assert_headers(|h| {
        header(h, "user-agent", Some("Rex-Test-B"));
        header(h, "referer", Some("http://example.test/b"));
        header(h, "authorization", Some("Bearer second"));
        header(h, "x-source-b", Some("beta"));
        header(h, "cookie", None);
        header(h, "x-source-a", None);
    });
    clean.assert_headers(|h| {
        assert!(h
            .get("user-agent")
            .is_none_or(|ua| !ua.starts_with("Rex-Test-")));
        for name in [
            "authorization",
            "cookie",
            "referer",
            "x-source-a",
            "x-source-b",
        ] {
            header(h, name, None);
        }
    });
}

#[tokio::test]
async fn real_mpv_init_panic_and_runtime_panic_guarantee_termination_notification() {
    // L2: Injected panic during mpv initialization must drop MpvLifecycleGuard and report terminated=true.
    let init_err = MpvActorHandle::spawn_with_init_panic_for_test(
        0,
        None,
        Arc::new(EventBroadcaster::default()),
        Arc::new(|_| {}),
        None,
    )
    .err()
    .expect("injected init panic must return SpawnError");
    assert!(
        init_err.terminated,
        "MpvLifecycleGuard must terminate handle before returning SpawnError"
    );

    // L6: Injected panic inside running actor loop must run mpv_terminate_destroy and signal terminated_notify.
    let (actor, mut lifecycle_rx) = start_actor_with_lifecycle();
    let mut term_rx = actor.terminated_notify();
    assert!(!*term_rx.borrow());

    actor
        .client
        .send(ActorCommand::ForcePanicForTest)
        .unwrap();

    tokio::time::timeout(COMMAND_DEADLINE, term_rx.wait_for(|&t| t))
        .await
        .expect("terminated_notify did not fire after actor panic")
        .unwrap();
    assert!(actor.is_terminated());
    assert!(!actor.is_alive());

    // ActorExited must have been emitted on the lifecycle channel.
    let mut saw_exited = false;
    while let Ok(ev) = lifecycle_rx.try_recv() {
        if matches!(ev, PlayerLifecycle::ActorExited { .. }) {
            saw_exited = true;
        }
    }
    assert!(saw_exited, "Actor must emit ActorExited after panic");
}

#[tokio::test]
async fn real_mpv_non_user_origin_blocks_malicious_m3u_external_references() {
    // §5.4 & §8: Serve a malicious M3U playlist over LocalProxy referencing a local trap HTTP server
    // and an attacker UNC path. With `access-references=no` and `load-unsafe-playlists=no`,
    // mpv MUST NOT connect to the trap server or expand the unsafe playlist.
    let trap_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    trap_listener.set_nonblocking(true).unwrap();
    let trap_port = trap_listener.local_addr().unwrap().port();

    let malicious_m3u = format!(
        "#EXTM3U\n#EXTINF:-1,Trap\nhttp://127.0.0.1:{trap_port}/evil.mkv\n\\\\attacker.invalid\\share\\leak.mkv\n"
    );
    let m3u_origin = HttpOrigin::new(malicious_m3u.into_bytes());
    let m3u_url = format!(
        "http://127.0.0.1:{}/v1/s/malicious_token_0123456789012345678901234/playlist.m3u",
        m3u_origin.port
    );

    let (actor, mut lifecycle_rx) = start_actor_with_lifecycle();
    let res = actor
        .client
        .request(|reply| {
            load_with_origin(
                m3u_url,
                MediaOrigin::LocalProxy {
                    port: m3u_origin.port,
                },
                None,
                None,
                &[],
                reply,
            )
        })
        .await
        .unwrap();
    assert!(
        res.is_ok(),
        "libmpv 2.7 must accept file-local access-references=no & load-unsafe-playlists=no: {res:?}"
    );

    // Wait briefly for mpv to fail loading the blocked playlist.
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        assert!(
            matches!(trap_listener.accept(), Err(ref e) if e.kind() == io::ErrorKind::WouldBlock),
            "mpv expanded malicious M3U reference and connected to trap server!"
        );
        if let Ok(PlayerLifecycle::Ended { .. }) = lifecycle_rx.try_recv() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    assert!(
        matches!(trap_listener.accept(), Err(ref e) if e.kind() == io::ErrorKind::WouldBlock),
        "mpv must never follow external references from non-UserProvided playlists"
    );
    shutdown(actor).await;
}

#[tokio::test]
async fn real_mpv_plays_plugin_proxy_hls_and_attaches_plugin_subtitles() {
    use crate::rexscript::media::PluginMediaProxy;
    use crate::rexscript::net::{
        HopFuture, RawHttpTransport, RexNetService, SingleHopRequest, SingleHopResponse,
    };
    use tokio_util::sync::CancellationToken;

    struct StaticHlsTransport {
        master_playlist: Vec<u8>,
        media_playlist: Vec<u8>,
        segment: Vec<u8>,
    }

    impl RawHttpTransport for StaticHlsTransport {
        fn execute_hop(&self, req: SingleHopRequest, _cancel: CancellationToken) -> HopFuture {
            let master_playlist = self.master_playlist.clone();
            let media_playlist = self.media_playlist.clone();
            let segment = self.segment.clone();
            Box::pin(async move {
                match req.url.path() {
                    "/live/master.m3u8" => Ok(SingleHopResponse {
                        status: 200,
                        headers: vec![(
                            "content-type".to_string(),
                            "application/vnd.apple.mpegurl".to_string(),
                        )],
                        body: master_playlist,
                    }),
                    "/live/sub/variant.m3u8" => Ok(SingleHopResponse {
                        status: 200,
                        headers: vec![(
                            "content-type".to_string(),
                            "application/vnd.apple.mpegurl".to_string(),
                        )],
                        body: media_playlist,
                    }),
                    "/live/sub/seg0.ts" => Ok(SingleHopResponse {
                        status: 200,
                        headers: vec![("content-type".to_string(), "video/mp2t".to_string())],
                        body: segment,
                    }),
                    _ => Ok(SingleHopResponse {
                        status: 404,
                        headers: Vec::new(),
                        body: Vec::new(),
                    }),
                }
            })
        }
    }

    let media = TestMedia::new();
    let mp4_path = media.generate("plugin_src.mp4", "96x64");
    // Remux generated MP4 into an MPEG-TS segment using the same FFmpeg binary
    let default_ffmpeg =
        Path::new(r"C:\apps\ffmpeg-master-latest-win64-gpl-shared\bin\ffmpeg.exe");
    let ffmpeg = std::env::var_os("REX_TEST_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if default_ffmpeg.is_file() {
                default_ffmpeg.into()
            } else {
                "ffmpeg".into()
            }
        });
    let ts_path = media.0.join("seg0.ts");
    let remux = Command::new(ffmpeg)
        .args(["-nostdin", "-loglevel", "error", "-i"])
        .arg(&mp4_path)
        .args(["-c", "copy", "-f", "mpegts"])
        .arg(&ts_path)
        .output()
        .expect("remux MP4 to MPEG-TS for HLS integration test");
    assert!(
        remux.status.success(),
        "{}",
        String::from_utf8_lossy(&remux.stderr)
    );
    let ts_bytes = fs::read(&ts_path).unwrap();

    // Multi-level HLS chain: master playlist -> variant sub-playlist -> MPEG-TS segment!
    let master_hls = b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=256000\nsub/variant.m3u8\n".to_vec();
    let media_hls = b"#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXTINF:1.0,\nseg0.ts\n#EXT-X-ENDLIST\n".to_vec();

    let sub_root = media.0.join("plugin-subs");
    fs::create_dir_all(&sub_root).unwrap();
    let initial_sub = sub_root.join("initial.srt");
    let dynamic_sub = sub_root.join("dynamic.srt");
    let outside_sub = media.0.join("outside.srt");
    fs::write(
        &initial_sub,
        "1\n00:00:00,000 --> 00:00:00,900\nInitial plugin subtitle\n",
    )
    .unwrap();
    fs::write(
        &dynamic_sub,
        "1\n00:00:00,000 --> 00:00:00,900\nDynamic sub-add plugin subtitle\n",
    )
    .unwrap();
    fs::write(
        &outside_sub,
        "1\n00:00:00,000 --> 00:00:00,900\nEscaped subtitle\n",
    )
    .unwrap();

    let net = Arc::new(RexNetService::with_transport(Arc::new(StaticHlsTransport {
        master_playlist: master_hls,
        media_playlist: media_hls,
        segment: ts_bytes,
    })));
    let proxy = PluginMediaProxy::new(net);
    let (lease_token, hls_url) = proxy
        .mint_lease(
            "https://cdn.example.com/live/master.m3u8",
            &BTreeMap::new(),
            0,
        )
        .await
        .unwrap();
    let port = proxy.port().unwrap();

    let actor = start_actor();
    let client = &actor.client;
    let loaded = client
        .request(|reply| ActorCommand::LoadMedia {
            options: Default::default(),
            url: hls_url,
            origin: MediaOrigin::PluginProxy { port },
            title: Some("Plugin HLS Test".to_string()),
            user_agent: None,
            referrer: None,
            headers: Vec::new(),
            start_secs: None,
            sub_files: vec![(
                initial_sub.to_string_lossy().into_owned(),
                MediaOrigin::PluginSubtitle {
                    root_dir: sub_root.clone(),
                },
            )],
            reply,
        })
        .await
        .unwrap()
        .expect("libmpv must accept MediaOrigin::PluginProxy and initial PluginSubtitle");
    proxy.bind_generation(&lease_token, loaded.generation);

    // Wait for real libmpv to decode the rewritten HLS stream and mount initial external subtitle
    let snap = wait_for(client, "plugin proxy HLS + initial subtitle", |s| {
        s.tracks.iter().any(|t| t.kind == "video")
            && s.tracks
                .iter()
                .filter(|t| t.kind == "subtitle" && t.is_external)
                .count()
                >= 1
    })
    .await;
    assert!(
        !snap
            .source_url
            .as_deref()
            .unwrap_or_default()
            .contains(&lease_token),
        "PluginProxy token must be redacted from PlayerSnapshot.source_url: {:?}",
        snap.source_url
    );

    // Blocker 2: live `ActorCommand::AddSubtitle` must mount a second subtitle track in libmpv!
    let added = client
        .request(|reply| ActorCommand::AddSubtitle {
            expected_gen: loaded.generation,
            path: dynamic_sub.to_string_lossy().into_owned(),
            origin: MediaOrigin::PluginSubtitle {
                root_dir: sub_root.clone(),
            },
            title: Some("ZH-Dynamic".to_string()),
            lang: Some("zh".to_string()),
            select_primary: false,
            reply,
        })
        .await
        .unwrap()
        .expect("AddSubtitle must succeed for valid materialized file and matching generation");

    let immediate = client
        .request(|reply| ActorCommand::GetSnapshot { reply })
        .await
        .unwrap();
    assert_eq!(immediate.selected_tracks, snap.selected_tracks);
    assert!(immediate.tracks.iter().any(|track| track.kind == "subtitle"
        && track.is_external
        && track.id == added.track_id
        && track.title.as_deref() == Some("ZH-Dynamic")));
    let (moved, _) = client
        .request(|reply| ActorCommand::SetTracks {
            expected_gen: loaded.generation,
            patch: TrackPatch {
                secondary: TrackChoice::Id(added.track_id),
                ..Default::default()
            },
            reply,
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        moved.selected_tracks.primary_subtitle_id,
        snap.selected_tracks.primary_subtitle_id
    );
    assert_eq!(
        moved.selected_tracks.secondary_subtitle_id,
        Some(added.track_id)
    );

    // Stale generation MUST be rejected
    let stale_res = client
        .request(|reply| ActorCommand::AddSubtitle {
            expected_gen: loaded.generation + 999,
            path: dynamic_sub.to_string_lossy().into_owned(),
            origin: MediaOrigin::PluginSubtitle {
                root_dir: sub_root.clone(),
            },
            title: None,
            lang: None,
            select_primary: true,
            reply,
        })
        .await
        .unwrap();
    assert!(stale_res.is_err(), "Stale generation AddSubtitle must fail");

    // Path outside subtitles root_dir MUST be rejected
    let outside_res = client
        .request(|reply| ActorCommand::AddSubtitle {
            expected_gen: loaded.generation,
            path: outside_sub.to_string_lossy().into_owned(),
            origin: MediaOrigin::PluginSubtitle {
                root_dir: sub_root.clone(),
            },
            title: None,
            lang: None,
            select_primary: true,
            reply,
        })
        .await
        .unwrap();
    assert!(outside_res.is_err(), "Subtitle outside root_dir must fail");

    proxy.revoke_generation(loaded.generation);
    proxy.shutdown();
    shutdown(actor).await;
}
