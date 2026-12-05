//! Native file selection and controlled player file I/O.

use std::fs::{self, File, OpenOptions};
use std::future::Future;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State, WebviewWindow};

use super::{
    actor::{ActorCommand, MediaOrigin},
    coordinator::PlaybackCoordinator,
    PlayerState, SubtitleAttachment,
};
use crate::error::{require_window_label, AppError, AppResult};
use crate::rexscript::types::DanmuComment;

const MIB: u64 = 1024 * 1024;
const MAX_DANMU_BYTES: u64 = 16 * MIB;
const MAX_COMMENTS: usize = 50_000;

fn is_reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn validate_disk_path(path: &Path) -> std::io::Result<()> {
    let invalid = || {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Expected an absolute local disk path",
        )
    };
    let mut components = path.components();
    #[cfg(windows)]
    {
        use std::path::Prefix;
        use windows::{
            core::PCWSTR,
            Win32::{
                Storage::FileSystem::GetDriveTypeW,
                System::WindowsProgramming::{
                    DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE,
                },
            },
        };
        let Some(Component::Prefix(prefix)) = components.next() else {
            return Err(invalid());
        };
        let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else {
            return Err(invalid());
        };
        let root = [u16::from(drive), 58, 92, 0];
        let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
        if !matches!(
            kind,
            DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK | DRIVE_CDROM
        ) {
            return Err(invalid());
        }
    }
    if components.next() != Some(Component::RootDir) {
        return Err(invalid());
    }
    for component in components {
        let Component::Normal(segment) = component else {
            return Err(invalid());
        };
        let segment = segment.to_str().ok_or_else(invalid)?;
        if segment.ends_with([' ', '.'])
            || segment.contains([':', '\0'])
            || crate::sources::smb::is_windows_dos_device_name(segment)
        {
            return Err(invalid());
        }
    }
    Ok(())
}

/// Hold directory handles while a validated path is in use. Windows opens these
/// without delete sharing so a validated directory cannot be replaced mid-operation.
fn lock_parent_chain(path: &Path, create: bool) -> std::io::Result<Vec<File>> {
    validate_disk_path(path)?;
    let mut handles = Vec::new();
    let ancestors: Vec<_> = path.ancestors().filter(|path| path.has_root()).collect();
    for dir in ancestors.into_iter().rev() {
        match fs::symlink_metadata(dir) {
            Ok(meta) if is_reparse(&meta) || !meta.is_dir() => {
                return Err(std::io::Error::other("Reparse point in directory chain"));
            }
            Ok(_) => {}
            Err(err) if create && err.kind() == std::io::ErrorKind::NotFound => {
                match fs::create_dir(dir) {
                    Ok(()) => {}
                    Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(err) => return Err(err),
                }
            }
            Err(err) => return Err(err),
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Open each directory without following reparse points or sharing delete access.
            // FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT.
            options
                .access_mode(0)
                .share_mode(3)
                .custom_flags(0x0220_0000);
        }
        #[cfg(not(windows))]
        if is_reparse(&fs::symlink_metadata(dir)?) {
            return Err(std::io::Error::other("Reparse point in directory chain"));
        }
        let handle = options.open(dir)?;
        let meta = handle.metadata()?;
        if !meta.is_dir() || is_reparse(&meta) {
            return Err(std::io::Error::other("Reparse point in directory chain"));
        }
        handles.push(handle);
    }
    Ok(handles)
}

struct LocalFile {
    file: File,
    path: PathBuf,
    _parents: Vec<File>,
}

#[derive(Clone, Copy)]
pub(super) enum FileKind {
    Subtitle,
    Danmu,
}

fn extension_limit(path: &Path, kind: FileKind) -> AppResult<u64> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match (kind, extension.as_str()) {
        (FileKind::Subtitle, "srt" | "ass" | "ssa" | "vtt") => Ok(20 * MIB),
        (FileKind::Subtitle, "sub" | "sup") => Ok(64 * MIB),
        (FileKind::Danmu, "xml" | "json") => Ok(MAX_DANMU_BYTES),
        _ => Err(kind.invalid()),
    }
}

impl FileKind {
    fn invalid(self) -> AppError {
        let code = match self {
            Self::Subtitle => "player.subtitleInvalid",
            Self::Danmu => "danmu.parseFailed",
        };
        AppError::non_retryable(code, "The selected file is not a supported local file")
    }
}

pub(super) struct VerifiedShader {
    pub path: String,
    _file: File,
    _parents: Vec<File>,
}

pub(super) fn verify_shader(path: &Path, expected: &str) -> Option<VerifiedShader> {
    use sha2::{Digest, Sha256};
    let parents = lock_parent_chain(path.parent()?, false).ok()?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1).custom_flags(0x0020_0000);
    }
    if is_reparse(&fs::symlink_metadata(path).ok()?) {
        return None;
    }
    let mut file = options.open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || is_reparse(&metadata) || metadata.len() > MIB {
        return None;
    }
    let mut contents = Vec::with_capacity(metadata.len() as usize);
    (&mut file).take(MIB + 1).read_to_end(&mut contents).ok()?;
    if format!("{:x}", Sha256::digest(contents)) != expected {
        return None;
    }
    Some(VerifiedShader {
        path: path.to_str()?.to_owned(),
        _file: file,
        _parents: parents,
    })
}

fn open_local_file(path: &Path, kind: FileKind) -> AppResult<LocalFile> {
    let invalid = |_| kind.invalid();
    validate_disk_path(path).map_err(invalid)?;
    let max = extension_limit(path, kind)?;
    let parents =
        lock_parent_chain(path.parent().ok_or_else(|| kind.invalid())?, false).map_err(invalid)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1).custom_flags(0x0020_0000);
    }
    if is_reparse(&fs::symlink_metadata(path).map_err(invalid)?) {
        return Err(kind.invalid());
    }
    let file = options.open(path).map_err(invalid)?;
    let meta = file.metadata().map_err(invalid)?;
    if !meta.is_file() || is_reparse(&meta) || meta.len() == 0 {
        return Err(kind.invalid());
    }
    if meta.len() > max {
        return Err(match kind {
            FileKind::Subtitle => kind.invalid(),
            FileKind::Danmu => {
                AppError::non_retryable("danmu.fileTooLarge", "The danmu file exceeds 16 MiB")
            }
        });
    }
    let canonical = fs::canonicalize(path).map_err(invalid)?;
    validate_disk_path(&canonical).map_err(invalid)?;
    Ok(LocalFile {
        file,
        path: canonical,
        _parents: parents,
    })
}

pub(super) fn validate_external_subtitle(path: &Path, canonical_path: &Path) -> bool {
    open_local_file(path, FileKind::Subtitle).is_ok_and(|file| file.path == canonical_path)
}

#[cfg(windows)]
fn pick_file(owner: usize, kind: FileKind) -> AppResult<PathBuf> {
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;
    use windows::core::{w, PWSTR};
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST,
        FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, SIGDN_FILESYSPATH,
    };

    let error =
        |_| AppError::non_retryable("player.dialogFailed", "Could not open the file picker");
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(error)?;
        let result = (|| {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(error)?;
            dialog
                .SetOptions(
                    dialog.GetOptions().map_err(error)?
                        | FOS_FORCEFILESYSTEM
                        | FOS_FILEMUSTEXIST
                        | FOS_PATHMUSTEXIST
                        | FOS_DONTADDTORECENT,
                )
                .map_err(error)?;
            let (label, filter) = match kind {
                FileKind::Subtitle => (w!("Subtitles"), w!("*.srt;*.ass;*.ssa;*.vtt;*.sub;*.sup")),
                FileKind::Danmu => (w!("Danmu"), w!("*.xml;*.json")),
            };
            dialog
                .SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: label,
                    pszSpec: filter,
                }])
                .map_err(error)?;
            match dialog.Show(Some(HWND(owner as *mut c_void))) {
                Ok(()) => {}
                Err(err) if err.code() == ERROR_CANCELLED.to_hresult() => {
                    return Err(AppError::non_retryable(
                        "player.dialogCancelled",
                        "File selection cancelled",
                    ))
                }
                Err(err) => return Err(error(err)),
            }
            let item = dialog.GetResult().map_err(error)?;
            let raw: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(error)?;
            let path = PathBuf::from(OsString::from_wide(raw.as_wide()));
            CoTaskMemFree(Some(raw.0.cast()));
            Ok(path)
        })();
        CoUninitialize();
        result
    }
}

#[cfg(not(windows))]
fn pick_file(_: usize, _: FileKind) -> AppResult<PathBuf> {
    Err(AppError::non_retryable(
        "player.dialogFailed",
        "Native file selection requires Windows",
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickerWindowChange {
    Fullscreen(bool),
    Topmost(bool),
}

async fn with_picker_window<T, ChangeResult, PickResult>(
    fullscreen: bool,
    topmost: bool,
    change: impl Fn(PickerWindowChange) -> ChangeResult,
    pick: impl FnOnce() -> PickResult,
) -> AppResult<T>
where
    ChangeResult: Future<Output = AppResult<()>>,
    PickResult: Future<Output = AppResult<T>>,
{
    use PickerWindowChange::{Fullscreen, Topmost};
    let result = async {
        if fullscreen {
            change(Fullscreen(false)).await?;
        }
        if topmost {
            change(Topmost(false)).await?;
        }
        pick().await
    }
    .await;
    let restore_fullscreen = if fullscreen {
        change(Fullscreen(true)).await
    } else {
        Ok(())
    };
    let restore_topmost = if topmost {
        change(Topmost(true)).await
    } else {
        Ok(())
    };
    result.and_then(|value| restore_fullscreen.and(restore_topmost).map(|()| value))
}

async fn pick_local_file(
    app: &AppHandle,
    state: &PlayerState,
    kind: FileKind,
) -> AppResult<LocalFile> {
    let dialog = state.dialog_lock.clone().lock_owned().await;
    let rt = state
        .get_runtime()
        .ok_or_else(|| AppError::non_retryable("player.notReady", "The player is unavailable"))?;
    let owner = rt.windows.host_hwnd_raw();
    // Each picker gets its own STA thread. Dropping a pending IPC response does
    // not interrupt the native dialog or window restoration.
    let (tx, rx) = tokio::sync::oneshot::channel();
    let task_app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _dialog = dialog;
        let before = rt.windows.current_window_state();
        let rt = &rt;
        let task_app = &task_app;
        let result = with_picker_window(
            before.fullscreen,
            before.topmost,
            |change| async move {
                let changed = match change {
                    PickerWindowChange::Fullscreen(fullscreen) => {
                        let actual = rt.windows.set_fullscreen(task_app, Some(fullscreen)).await;
                        if let Ok(fullscreen) = actual {
                            let _ = rt
                                .actor
                                .client
                                .send(ActorCommand::SyncFullscreenFlag { fullscreen });
                        }
                        actual.map(|actual| actual == fullscreen)
                    }
                    PickerWindowChange::Topmost(topmost) => rt
                        .windows
                        .set_topmost(task_app, topmost)
                        .await
                        .map(|actual| actual == topmost),
                };
                if changed == Ok(true) {
                    Ok(())
                } else {
                    Err(AppError::non_retryable(
                        "player.dialogFailed",
                        "Could not update the player window for the file picker",
                    ))
                }
            },
            || async move {
                tokio::task::spawn_blocking(move || {
                    pick_file(owner, kind).and_then(|path| open_local_file(&path, kind))
                })
                .await
                .map_err(|_| AppError::internal("File picker worker failed"))?
            },
        )
        .await;
        let _ = tx.send(result);
    });
    rx.await
        .map_err(|_| AppError::internal("File picker response unavailable"))?
}

#[tauri::command]
pub async fn player_pick_and_add_subtitle(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, PlayerState>,
    coordinator: State<'_, PlaybackCoordinator>,
    expected_gen: u64,
    select_primary: Option<bool>,
) -> AppResult<SubtitleAttachment> {
    require_window_label(&window, &["player"], "player_pick_and_add_subtitle")?;
    coordinator
        .active_session_context(expected_gen)
        .await
        .map_err(|_| super::tuning::stale_generation())?;
    let file = pick_local_file(&app, &state, FileKind::Subtitle).await?;
    coordinator
        .active_session_context(expected_gen)
        .await
        .map_err(|_| super::tuning::stale_generation())?;
    let target = file
        .path
        .to_str()
        .ok_or_else(|| FileKind::Subtitle.invalid())?;
    state
        .add_subtitle_coordinated(
            expected_gen,
            target.to_string(),
            MediaOrigin::UserExternalSubtitle {
                canonical_path: file.path.clone(),
            },
            None,
            None,
            select_primary.unwrap_or(true),
        )
        .await
        .map_err(|error| {
            if error.code == "player.staleGeneration" {
                error
            } else {
                FileKind::Subtitle.invalid()
            }
        })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalDanmuImportResultDto {
    pub file_name: String,
    pub format: &'static str,
    pub total_count: usize,
    pub truncated: bool,
    pub generation: u64,
    pub comments: Vec<DanmuComment>,
}

fn normalize_comment(
    time: f64,
    mode: Option<u32>,
    color: Option<u32>,
    text: &str,
) -> Option<(f64, DanmuComment)> {
    if !time.is_finite() || time < 0.0 {
        return None;
    }
    let m: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
    if m.trim().is_empty() {
        return None;
    }
    let mode = mode.filter(|mode| matches!(mode, 4 | 5)).unwrap_or(1);
    let color = color
        .filter(|color| *color <= 0xff_ffff)
        .unwrap_or(0xff_ffff);
    Some((
        time,
        DanmuComment {
            p: format!("{time:.3},{mode},{color}"),
            m,
        },
    ))
}

fn parse_p(p: &str, color_column: usize, text: &str) -> Option<(f64, DanmuComment)> {
    let mut fields = p.split(',');
    let time = fields.next()?.parse().ok()?;
    let mode = fields.next()?.parse().ok();
    let color = fields
        .nth(color_column - 2)
        .and_then(|field| field.parse().ok());
    normalize_comment(time, mode, color, text)
}

#[derive(Default)]
struct ImportComments {
    total: usize,
    retained: Vec<(f64, DanmuComment)>,
}

impl ImportComments {
    fn push(&mut self, comment: Option<(f64, DanmuComment)>) {
        if let Some(comment) = comment {
            self.total += 1;
            if self.retained.len() < MAX_COMMENTS {
                self.retained.push(comment);
            }
        }
    }
}

fn parse_xml(xml: &str, comments: &mut ImportComments) -> AppResult<()> {
    use quick_xml::events::Event;
    let invalid = || AppError::non_retryable("danmu.parseFailed", "Invalid Bilibili XML");
    if xml.contains("<!ENTITY") || xml.contains("<!DOCTYPE") {
        return Err(invalid());
    }
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut pending: Option<(String, String)> = None;
    let mut roots = 0;
    let mut depth = 0usize;
    loop {
        let event = reader.read_event().map_err(|_| invalid())?;
        match event {
            Event::Start(start) => {
                if pending.is_some() {
                    return Err(invalid());
                }
                if depth == 0 {
                    roots += 1;
                }
                depth += 1;
                if start.name().as_ref() == b"d" {
                    let attribute = start.try_get_attribute("p").map_err(|_| invalid())?;
                    pending = Some((
                        attribute
                            .map(|a| a.unescape_value().map(|p| p.into_owned()))
                            .transpose()
                            .map_err(|_| invalid())?
                            .unwrap_or_default(),
                        String::new(),
                    ));
                }
            }
            Event::Empty(_) => {
                if depth == 0 {
                    roots += 1;
                }
                if pending.is_some() {
                    return Err(invalid());
                }
            }
            Event::Text(text) => {
                let text = text.xml_content().map_err(|_| invalid())?;
                if depth == 0 && !text.trim().is_empty() {
                    return Err(invalid());
                }
                if let Some((_, current)) = &mut pending {
                    current.push_str(&text);
                }
            }
            Event::CData(data) => {
                if depth == 0 {
                    return Err(invalid());
                }
                if let Some((_, current)) = &mut pending {
                    current.push_str(&data.decode().map_err(|_| invalid())?);
                }
            }
            Event::GeneralRef(reference) => {
                if depth == 0 {
                    return Err(invalid());
                }
                let value = reference.decode().map_err(|_| invalid())?;
                let encoded = format!("&{value};");
                let decoded = quick_xml::escape::unescape(&encoded).map_err(|_| invalid())?;
                if let Some((_, current)) = &mut pending {
                    current.push_str(&decoded);
                }
            }
            Event::End(end) => {
                depth = depth.checked_sub(1).ok_or_else(invalid)?;
                if end.name().as_ref() == b"d" {
                    if let Some((p, text)) = pending.take() {
                        comments.push(parse_p(&p, 3, &text));
                    }
                }
            }
            Event::DocType(_) => return Err(invalid()),
            Event::Eof => break,
            _ => {}
        }
    }
    if roots != 1 || depth != 0 || pending.is_some() {
        return Err(invalid());
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(untagged)]
enum JsonColor {
    Number(u32),
    Hex(String),
}

#[derive(Deserialize)]
struct GenericJsonComment<'a> {
    time: f64,
    #[serde(borrow)]
    mode: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow)]
    color: Option<&'a serde_json::value::RawValue>,
    text: String,
}

struct JsonCommentArray<'a> {
    comments: &'a mut ImportComments,
    generic: bool,
}

impl<'de> serde::de::DeserializeSeed<'de> for JsonCommentArray<'_> {
    type Value = ();

    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> serde::de::Visitor<'de> for JsonCommentArray<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("an array of danmu comments")
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(raw) = seq.next_element::<&serde_json::value::RawValue>()? {
            let comment = if self.generic {
                serde_json::from_str::<GenericJsonComment>(raw.get())
                    .ok()
                    .and_then(|value| {
                        let color = value
                            .color
                            .and_then(|raw| serde_json::from_str::<JsonColor>(raw.get()).ok())
                            .and_then(|color| match color {
                                JsonColor::Number(color) => Some(color),
                                JsonColor::Hex(text) => match text.strip_prefix('#') {
                                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                                    None => text.parse().ok(),
                                },
                            });
                        let mode = value
                            .mode
                            .and_then(|raw| serde_json::from_str(raw.get()).ok());
                        normalize_comment(value.time, mode, color, &value.text)
                    })
            } else {
                serde_json::from_str::<DanmuComment>(raw.get())
                    .ok()
                    .and_then(|value| parse_p(&value.p, 2, &value.m))
            };
            self.comments.push(comment);
        }
        Ok(())
    }
}

struct DandanplayJson<'a>(&'a mut ImportComments);

impl<'de> serde::de::Visitor<'de> for DandanplayJson<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a Dandanplay comments object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        use serde::de::Error;
        let mut found = false;
        while let Some(key) = map.next_key::<String>()? {
            if key == "comments" {
                if found {
                    return Err(A::Error::duplicate_field("comments"));
                }
                map.next_value_seed(JsonCommentArray {
                    comments: self.0,
                    generic: false,
                })?;
                found = true;
            } else {
                map.next_value::<serde::de::IgnoredAny>()?;
            }
        }
        if !found {
            return Err(A::Error::missing_field("comments"));
        }
        Ok(())
    }
}

fn parse_danmu(
    bytes: &[u8],
    file_name: String,
    generation: u64,
) -> AppResult<LocalDanmuImportResultDto> {
    use serde::de::Deserializer as _;
    use std::borrow::Cow;
    if bytes.len() as u64 > MAX_DANMU_BYTES {
        return Err(AppError::non_retryable(
            "danmu.fileTooLarge",
            "The danmu file exceeds 16 MiB",
        ));
    }
    let invalid = || {
        AppError::non_retryable(
            "danmu.parseFailed",
            "Could not parse the selected danmu file",
        )
    };
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => encoding_rs::GB18030
            .decode_without_bom_handling_and_without_replacement(bytes)
            .ok_or_else(invalid)?,
    };
    let mut comments = ImportComments::default();
    let format = if text.trim_start().starts_with('<') {
        parse_xml(&text, &mut comments)?;
        "bilibili_xml"
    } else {
        let mut parser = serde_json::Deserializer::from_str(&text);
        let generic = text.trim_start().starts_with('[');
        if generic {
            parser
                .deserialize_seq(JsonCommentArray {
                    comments: &mut comments,
                    generic: true,
                })
                .map_err(|_| invalid())?;
        } else {
            parser
                .deserialize_map(DandanplayJson(&mut comments))
                .map_err(|_| invalid())?;
        }
        parser.end().map_err(|_| invalid())?;
        if generic {
            "generic_json"
        } else {
            "dandanplay_json"
        }
    };
    comments.retained.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(LocalDanmuImportResultDto {
        file_name,
        format,
        generation,
        total_count: comments.total,
        truncated: comments.total > MAX_COMMENTS,
        comments: comments
            .retained
            .into_iter()
            .map(|(_, comment)| comment)
            .collect(),
    })
}

#[tauri::command]
pub async fn player_import_local_danmu(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, PlayerState>,
    coordinator: State<'_, PlaybackCoordinator>,
    expected_gen: u64,
) -> AppResult<LocalDanmuImportResultDto> {
    require_window_label(&window, &["player"], "player_import_local_danmu")?;
    coordinator
        .active_session_context(expected_gen)
        .await
        .map_err(|_| super::tuning::stale_generation())?;
    let file = pick_local_file(&app, &state, FileKind::Danmu).await?;
    coordinator
        .active_session_context(expected_gen)
        .await
        .map_err(|_| super::tuning::stale_generation())?;
    let result = tokio::task::spawn_blocking(move || {
        let mut bytes = Vec::new();
        (&file.file)
            .take(MAX_DANMU_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| FileKind::Danmu.invalid())?;
        let name = file
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        parse_danmu(&bytes, name, expected_gen)
    })
    .await
    .map_err(|_| AppError::internal("Danmu import worker failed"))??;
    coordinator
        .active_session_context(expected_gen)
        .await
        .map_err(|_| super::tuning::stale_generation())?;
    Ok(result)
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenshotMode {
    #[default]
    Subtitles,
    Video,
}

impl ScreenshotMode {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Subtitles => "subtitles",
            Self::Video => "video",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotResultDto {
    pub file_name: String,
    pub folder_label: &'static str,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub position_sec: f64,
}

fn safe_title(title: &str) -> String {
    let clean: String = title
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-'))
        .take(40)
        .collect();
    let clean = clean.trim();
    if clean.is_empty() || crate::sources::smb::is_windows_dos_device_name(clean) {
        "video".to_string()
    } else {
        clean.to_string()
    }
}

#[cfg(windows)]
fn pictures_rex() -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok()?;
        let path = PathBuf::from(OsString::from_wide(raw.as_wide())).join("Rex");
        CoTaskMemFree(Some(raw.0.cast()));
        Some(path)
    }
}

#[cfg(not(windows))]
fn pictures_rex() -> Option<PathBuf> {
    None
}

pub(super) fn write_screenshot(
    data_dir: &Path,
    title: &str,
    position: f64,
    take: impl FnOnce(&str) -> Result<(), super::ffi::MpvError>,
) -> AppResult<ScreenshotResultDto> {
    let error =
        || AppError::non_retryable("player.screenshotFailed", "Could not save the screenshot");
    let (folder, _parents, label) = pictures_rex()
        .and_then(|folder| {
            lock_parent_chain(&folder, true)
                .ok()
                .map(|guards| (folder, guards, "Pictures/Rex"))
        })
        .or_else(|| {
            let folder = data_dir.join("screenshots");
            lock_parent_chain(&folder, true)
                .ok()
                .map(|guards| (folder, guards, "Rex/screenshots"))
        })
        .ok_or_else(error)?;
    write_screenshot_in(&folder, title, position, label, take)
}

fn write_screenshot_in(
    folder: &Path,
    title: &str,
    position: f64,
    folder_label: &'static str,
    take: impl FnOnce(&str) -> Result<(), super::ffi::MpvError>,
) -> AppResult<ScreenshotResultDto> {
    let error =
        || AppError::non_retryable("player.screenshotFailed", "Could not save the screenshot");
    let stamp = time::OffsetDateTime::now_utc();
    let (hour, minute, second) = stamp.to_hms();
    let title = safe_title(title);
    let random = uuid::Uuid::new_v4().simple().to_string();
    let file_name = format!(
        "Rex_{title}_{:04}{:02}{:02}_{hour:02}{minute:02}{second:02}_{}s_{}.png",
        stamp.year(),
        u8::from(stamp.month()),
        stamp.day(),
        position.max(0.0) as u64,
        &random[..4]
    );
    let path = folder.join(&file_name);
    let target = path.to_str().ok_or_else(error)?;
    let mut options = OpenOptions::new();
    options.create_new(true).write(true).read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(3);
    }
    let mut reserved = options.open(&path).map_err(|_| error())?;
    let mut header = [0; 24];
    let valid = take(target).is_ok()
        && reserved.read_exact(&mut header).is_ok()
        && &header[..16] == b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    drop(reserved);
    if !valid {
        let _ = fs::remove_file(path);
        return Err(error());
    }
    let width = u32::from_be_bytes(header[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(header[20..24].try_into().unwrap());
    Ok(ScreenshotResultDto {
        file_name,
        folder_label,
        width: Some(width),
        height: Some(height),
        position_sec: position,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn picker_restores_fullscreen_before_topmost_on_every_exit_path() {
        use std::{cell::RefCell, future::ready};
        use PickerWindowChange::{Fullscreen, Topmost};

        for code in [None, Some("player.dialogCancelled"), Some("internal.error")] {
            let changes = RefCell::new(Vec::new());
            let result = with_picker_window(
                true,
                true,
                |change| {
                    changes.borrow_mut().push(change);
                    ready(Ok(()))
                },
                || {
                    assert_eq!(*changes.borrow(), [Fullscreen(false), Topmost(false)]);
                    ready(code.map_or(Ok(()), |code| {
                        Err(AppError::non_retryable(code, "picker outcome"))
                    }))
                },
            )
            .await;
            assert_eq!(result.err().as_ref().map(|error| error.code.as_str()), code);
            assert_eq!(
                *changes.borrow(),
                [
                    Fullscreen(false),
                    Topmost(false),
                    Fullscreen(true),
                    Topmost(true)
                ]
            );
        }

        let changes = RefCell::new(Vec::new());
        let result = with_picker_window(
            true,
            true,
            |change| {
                changes.borrow_mut().push(change);
                ready(if matches!(change, Topmost(false) | Fullscreen(true)) {
                    Err(AppError::non_retryable(
                        "player.dialogFailed",
                        "window change failed",
                    ))
                } else {
                    Ok(())
                })
            },
            || -> std::future::Ready<AppResult<()>> {
                panic!("picker must not open after failed setup")
            },
        )
        .await;
        assert_eq!(result.unwrap_err().code, "player.dialogFailed");
        assert_eq!(
            *changes.borrow(),
            [
                Fullscreen(false),
                Topmost(false),
                Fullscreen(true),
                Topmost(true)
            ]
        );
    }

    #[test]
    fn bilibili_reorders_color_with_safe_entity_decoding() {
        let xml = br#"<i><d p="1.25,5,25,1122867,0,0,u,7">A &amp; B &#x4E2D;</d></i>"#;
        let result = parse_danmu(xml, "notes.xml".into(), 8).unwrap();
        assert_eq!(result.comments[0].p, "1.250,5,1122867");
        assert_eq!(result.comments[0].m, "A & B \u{4E2D}");
        assert_eq!(result.generation, 8);
        assert!(parse_danmu(b"<!DOCTYPE i><i />", "notes.xml".into(), 8).is_err());
        assert!(parse_danmu(b"<!ENTITY sample 'text'><i />", "notes.xml".into(), 8).is_err());
    }

    #[test]
    fn json_formats_and_limits() {
        let json =
            br#"{"comments":[{"p":"3,5,3322,id","m":"second"},{"p":"1,2,bad,id","m":"first"}]}"#;
        let result = parse_danmu(json, "notes.json".into(), 1).unwrap();
        assert_eq!(result.comments[0].p, "1.000,1,16777215");
        assert_eq!(result.comments[1].p, "3.000,5,3322");
        let json = format!(
            "[{}]",
            vec![r##"{"time":2,"mode":4,"color":"#0000ff","text":"hi"}"##; MAX_COMMENTS + 1]
                .join(",")
        );
        let result = parse_danmu(json.as_bytes(), "notes.json".into(), 1).unwrap();
        assert!(result.truncated);
        assert_eq!(result.comments.len(), MAX_COMMENTS);
        assert_eq!(result.comments[0].p, "2.000,4,255");
        assert_eq!(
            parse_danmu(&vec![0; MAX_DANMU_BYTES as usize + 1], "x.xml".into(), 1)
                .unwrap_err()
                .code,
            "danmu.fileTooLarge"
        );
    }

    #[test]
    fn screenshot_names_and_dimensions_come_from_the_controlled_png() {
        let dir =
            std::env::temp_dir().join(format!("rex-screenshot-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let guards = lock_parent_chain(&dir, false).unwrap();
        let result = write_screenshot_in(&dir, "sub/path?", 17.25, "test", |target| {
            assert_eq!(Path::new(target).parent(), Some(dir.as_path()));
            fs::write(
                target,
                b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x02\x80\0\0\x01\x68",
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!((result.width, result.height), (Some(640), Some(360)));
        assert!(result.file_name.starts_with("Rex_subpath_"));
        assert!(!result.file_name.contains(['/', '\\', '?']));
        assert!(dir.join(&result.file_name).is_file());
        fs::remove_file(dir.join(result.file_name)).unwrap();
        drop(guards);
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn screenshot_titles_and_subtitle_extensions_are_bounded() {
        assert_eq!(safe_title("a/b\\c?<>x \u{6587}"), "abcx \u{6587}");
        assert_eq!(safe_title("CON"), "video");
        assert_eq!(safe_title(&"x".repeat(90)).len(), 40);
        assert!(extension_limit(Path::new("track.zip"), FileKind::Subtitle).is_err());
        assert_eq!(
            extension_limit(Path::new("track.SUP"), FileKind::Subtitle).unwrap(),
            64 * MIB
        );
    }
}
