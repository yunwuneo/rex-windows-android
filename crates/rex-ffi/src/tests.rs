use super::*;
use rex_core::{
    error::{Bytes, Ticks},
    storage::secrets::SecretKind,
};
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;
use zeroize::Zeroizing;

struct TestBridge(Arc<AtomicBool>);

impl AndroidSecretBridge for TestBridge {
    fn is_available(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    // Deterministic test double. Device encryption is provided by Android Keystore.
    fn encrypt(&self, target: String, bytes: Vec<u8>) -> Result<Vec<u8>, AndroidSecretError> {
        let mut result = vec![2, 12];
        result.extend([0; 12]);
        result.extend(bytes.into_iter().map(|b| b ^ 0xa7));
        let tag = target.bytes().fold(0, u8::wrapping_add);
        result.extend([tag; 16]);
        Ok(result)
    }

    fn decrypt(&self, target: String, bytes: Vec<u8>) -> Result<Vec<u8>, AndroidSecretError> {
        let tag = target.bytes().fold(0, u8::wrapping_add);
        if bytes[bytes.len() - 16..] != [tag; 16] {
            return Err(AndroidSecretError::Corrupt);
        }
        Ok(bytes[14..bytes.len() - 16]
            .iter()
            .map(|b| b ^ 0xa7)
            .collect())
    }
}

struct IgnoreEvents;
impl RexEventListener for IgnoreEvents {
    fn on_event(&self, _: String, _: String) {}
}

fn handle(temp: &TempDir, available: Arc<AtomicBool>) -> Arc<RexCoreHandle> {
    RexCoreHandle::new(
        temp.path().join("files").to_string_lossy().into_owned(),
        temp.path().join("cache").to_string_lossy().into_owned(),
        "test-device".into(),
        "Test TV".into(),
        "android-tv".into(),
        Box::new(TestBridge(available)),
        Box::new(IgnoreEvents),
    )
    .unwrap()
}

#[tokio::test]
async fn fresh_handle_seeds_default_environment_and_home_board() {
    use rex_core::workspace::{boards::HomeBoardDto, environments::EnvironmentDto};

    let temp = TempDir::new().unwrap();
    let core = handle(&temp, Arc::new(AtomicBool::new(true)));

    let environments: Vec<EnvironmentDto> =
        serde_json::from_str(&core.environment_list().await.unwrap()).unwrap();
    let default_environment = environments
        .iter()
        .find(|env| env.id == "env-default")
        .unwrap();
    let boards: Vec<HomeBoardDto> = serde_json::from_str(
        &core
            .board_list(default_environment.id.clone())
            .await
            .unwrap(),
    )
    .unwrap();
    let default_board = boards
        .iter()
        .find(|board| board.id == "board-default")
        .unwrap();
    assert!(!default_board.sections.is_empty());

    core.shutdown().await.unwrap();
}

#[tokio::test]
async fn forwards_to_own_runtime_maps_panics_and_shuts_down() {
    let temp = TempDir::new().unwrap();
    let core = handle(&temp, Arc::new(AtomicBool::new(true)));
    let name = core
        .run_on_rt(|_| async {
            tokio::time::sleep(Duration::from_millis(1)).await;
            Ok(std::thread::current().name().unwrap_or_default().to_owned())
        })
        .await
        .unwrap();
    assert_eq!(name, "rex-core");
    let error = core
        .run_on_rt::<(), _, _>(|_| async { panic!("expected test panic") })
        .await
        .unwrap_err();
    assert!(matches!(error, RexFfiError::App { code, .. } if code == "internal.taskPanicked"));
    assert!(core
        .about_info()
        .await
        .unwrap()
        .contains("Rex for Android TV"));
    let (a, b) = tokio::join!(core.shutdown(), core.shutdown());
    a.unwrap();
    b.unwrap();
    assert!(
        matches!(core.settings_get_all().await, Err(RexFfiError::App { code, .. }) if code == "core.closed")
    );
    drop(core);
    assert!(temp.path().join("files/rex.db").is_file());
    assert!(temp.path().join("cache/cache.db").is_file());
}

#[tokio::test]
async fn uses_encrypted_blobs_memory_fallback_and_startup_orphan_gc() {
    let temp = TempDir::new().unwrap();
    let available = Arc::new(AtomicBool::new(true));
    let core = handle(&temp, available.clone());
    let orphan = core
        .run_on_rt(|state| async move {
            let target = state
                .secrets
                .put(
                    SecretKind::SmbPassword,
                    "orphan",
                    Zeroizing::new("unique-test-secret".into()),
                    "",
                )
                .await?;
            let blob_target = target.clone();
            let blob: Vec<u8> = state
                .db
                .read(move |conn| {
                    conn.query_row(
                        "SELECT cipher_blob FROM secret_blobs WHERE target_name = ?1",
                        [blob_target],
                        |row| row.get(0),
                    )
                    .map_err(rex_core::storage::db::map_sqlite_err)
                })
                .await?;
            assert!(blob.starts_with(&[2, 12]));
            assert!(!blob.windows(18).any(|w| w == b"unique-test-secret"));
            assert_eq!(&*state.secrets.get(&target).await?, "unique-test-secret");
            Ok(target)
        })
        .await
        .unwrap();
    available.store(false, Ordering::Relaxed);
    core.run_on_rt(|state| async move {
        let target = state
            .secrets
            .put(
                SecretKind::SmbPassword,
                "volatile",
                Zeroizing::new("memory-only".into()),
                "",
            )
            .await?;
        assert!(state.secrets.is_degraded_to_memory());
        assert_eq!(&*state.secrets.get(&target).await?, "memory-only");
        let count: u32 = state
            .db
            .read(move |conn| {
                conn.query_row(
                    "SELECT COUNT(*) FROM secret_blobs WHERE target_name = ?1",
                    [target],
                    |row| row.get(0),
                )
                .map_err(rex_core::storage::db::map_sqlite_err)
            })
            .await?;
        assert_eq!(count, 0);
        Ok(())
    })
    .await
    .unwrap();
    core.shutdown().await.unwrap();
    let reopened = handle(&temp, available);
    reopened
        .run_on_rt(move |state| async move {
            assert!(matches!(
                state.secrets.get(&orphan).await,
                Err(rex_core::storage::secrets::SecretError::NotFound)
            ));
            Ok(())
        })
        .await
        .unwrap();
    reopened.shutdown().await.unwrap();
}

#[test]
fn preserves_64_bit_strings_and_structured_errors() {
    let ticks = Ticks(9_007_199_254_740_993);
    let bytes = Bytes(u64::MAX);
    let payload = encode((ticks, bytes)).unwrap();
    assert_eq!(payload, r#"["9007199254740993","18446744073709551615"]"#);
    assert_eq!(decode::<(Ticks, Bytes)>(&payload).unwrap(), (ticks, bytes));
    assert!(decode::<Ticks>("9007199254740993").is_err());
    assert!(decode::<Bytes>(r#""1e4""#).is_err());
    let error: RexFfiError = AppError::new(
        "storage.conflict",
        "conflict",
        true,
        Some(serde_json::json!({"currentRev": 9})),
    )
    .into();
    let RexFfiError::App {
        code,
        message,
        retryable,
        details_json,
    } = error;
    assert_eq!(code, "storage.conflict");
    assert_eq!(message, "conflict");
    assert!(retryable);
    assert_eq!(details_json.as_deref(), Some(r#"{"currentRev":9}"#));
}

#[tokio::test]
async fn returns_an_image_file_and_keeps_image_paths_private() {
    const SAMPLE: &[u8] = b"\x89PNG\r\n\x1a\nabcdefghijklmnop";
    let temp = TempDir::new().unwrap();
    let core = handle(&temp, Arc::new(AtomicBool::new(true)));
    let id = core
        .run_on_rt(|state| async move {
            let env = rex_core::workspace::environments::create_environment_core(
                &state.db,
                "Demo".into(),
                None,
                None,
            )
            .await?;
            let avatars = state.db.data_dir().join("avatars");
            tokio::fs::create_dir_all(&avatars).await.unwrap();
            tokio::fs::write(avatars.join("test.png"), SAMPLE)
                .await
                .unwrap();
            let id = env.id.clone();
            state
                .db
                .write(move |tx| {
                    tx.execute(
                        "UPDATE environments SET custom_avatar_path = 'test.png' WHERE id = ?1",
                        [id],
                    )
                    .map_err(rex_core::storage::db::map_sqlite_err)?;
                    Ok(())
                })
                .await?;
            Ok(env.id)
        })
        .await
        .unwrap();
    let image = core
        .fetch_rex_img_file(format!("rex-img://localhost/avatar/{id}?v=1"))
        .await
        .unwrap();
    assert!(Path::new(&image.file_path)
        .starts_with(temp.path().join("files/avatars").canonicalize().unwrap()));
    assert_eq!(std::fs::read(image.file_path).unwrap(), SAMPLE);
    assert_eq!(image.content_type, "image/png");
    assert!(image.is_immutable);
    assert!(core
        .fetch_rex_img_file("rex-img://localhost/avatar/..%2ftest".into())
        .await
        .is_err());
    core.shutdown().await.unwrap();
}

#[tokio::test]
async fn android_settings_are_validated_and_windows_player_scope_is_preserved() {
    let temp = TempDir::new().unwrap();
    let core = handle(&temp, Arc::new(AtomicBool::new(true)));
    let afr = core
        .settings_get("player.autoFrameRate".into())
        .await
        .unwrap();
    assert_eq!(
        decode::<serde_json::Value>(&afr).unwrap()["value"],
        "seamless"
    );
    let change = core
        .settings_set(r#"{"key":"player.hwdec","value":"mediacodec-copy","expectedRev":0}"#.into())
        .await
        .unwrap();
    assert_eq!(
        decode::<serde_json::Value>(&change).unwrap()["value"],
        "mediacodec-copy"
    );
    assert!(core
        .settings_set(r#"{"key":"audio.engine","value":"wasapi"}"#.into())
        .await
        .is_err());
    let automatic_subtitles = core
        .settings_set(r#"{"key":"subtitle.preferredLang","value":"auto","expectedRev":0}"#.into())
        .await
        .unwrap();
    assert_eq!(
        decode::<serde_json::Value>(&automatic_subtitles).unwrap()["value"],
        "auto"
    );
    core.run_on_rt(move |state| async move {
        assert!(rex_core::storage::get_setting_for_window(
            &state.db,
            "player",
            "player.androidEngine"
        )
        .await
        .is_err());
        Ok(())
    })
    .await
    .unwrap();
    core.shutdown().await.unwrap();
}

#[tokio::test]
async fn ffi_proxy_mutations_invalidate_both_drivemby_and_rexscript_net() {
    let temp = TempDir::new().unwrap();
    let core = handle(&temp, Arc::new(AtomicBool::new(true)));

    let gen0 = core
        .run_on_rt(|state| async move { Ok(state.hub.net().proxy_generation()) })
        .await
        .unwrap();

    // 1. settings_set("proxy.enabled")
    core.settings_set(r#"{"key":"proxy.enabled","value":true,"expectedRev":0}"#.into())
        .await
        .unwrap();
    let gen1 = core
        .run_on_rt(|state| async move { Ok(state.hub.net().proxy_generation()) })
        .await
        .unwrap();
    assert!(gen1 > gen0);

    // 2. service_config_upsert
    core.service_config_upsert(
        serde_json::json!({
            "serviceId": "proxy:ext",
            "serviceKind": "reverse_proxy",
            "config": {
                "proxyUrl": "http://127.0.0.1:7890",
                "enabled": true,
                "applyToExternal": true
            },
            "secretAction": "keep"
        })
        .to_string(),
    )
    .await
    .unwrap();
    let gen2 = core
        .run_on_rt(|state| async move { Ok(state.hub.net().proxy_generation()) })
        .await
        .unwrap();
    assert!(gen2 > gen1);

    // 3. service_config_delete
    core.service_config_delete("proxy:ext".into()).await.unwrap();
    let gen3 = core
        .run_on_rt(|state| async move { Ok(state.hub.net().proxy_generation()) })
        .await
        .unwrap();
    assert!(gen3 > gen2);

    // 4. settings_set_batch
    core.settings_set_batch(r#"[{"key":"proxy.enabled","value":false}]"#.into())
        .await
        .unwrap();
    let gen4 = core
        .run_on_rt(|state| async move { Ok(state.hub.net().proxy_generation()) })
        .await
        .unwrap();
    assert!(gen4 > gen3);

    core.shutdown().await.unwrap();
}
