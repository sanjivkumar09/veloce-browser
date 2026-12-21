use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use windows::core::{w, Result, HSTRING};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    Common::COMDLG_FILTERSPEC, FileOpenDialog, FileSaveDialog, IFileDialog, IShellItem,
    SHCreateItemFromParsingName, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT,
    FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};

pub enum Picker {
    Folder,
    OpenBookmarks,
    OpenImage,
    SaveBookmarks,
    SaveDownload,
    OpenSession,
    SaveSession,
}

pub unsafe fn choose(owner: HWND, kind: Picker, initial: &Path) -> Result<Option<PathBuf>> {
    let save = matches!(
        kind,
        Picker::SaveBookmarks | Picker::SaveDownload | Picker::SaveSession
    );
    let dialog: IFileDialog = CoCreateInstance(
        if save {
            &FileSaveDialog
        } else {
            &FileOpenDialog
        },
        None,
        CLSCTX_INPROC_SERVER,
    )?;
    let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST;
    options |= match kind {
        Picker::Folder => FOS_PICKFOLDERS,
        Picker::OpenBookmarks | Picker::OpenImage | Picker::OpenSession => FOS_FILEMUSTEXIST,
        _ => FOS_OVERWRITEPROMPT,
    };
    dialog.SetOptions(options)?;
    dialog.SetTitle(match kind {
        Picker::Folder => w!("Choose download folder"),
        Picker::OpenBookmarks => w!("Import bookmarks"),
        Picker::OpenImage => w!("Choose Wallpaper Image"),
        Picker::SaveBookmarks => w!("Export bookmarks"),
        Picker::SaveDownload => w!("Save download"),
        Picker::OpenSession => w!("Import Session / Workspaces"),
        Picker::SaveSession => w!("Export Session / Workspaces"),
    })?;
    if matches!(kind, Picker::OpenBookmarks | Picker::SaveBookmarks) {
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: w!("Bookmarks HTML"),
            pszSpec: w!("*.html;*.htm"),
        }])?;
        dialog.SetDefaultExtension(w!("html"))?;
    } else if matches!(kind, Picker::OpenSession | Picker::SaveSession) {
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: w!("Veloce Session JSON"),
            pszSpec: w!("*.json"),
        }])?;
        dialog.SetDefaultExtension(w!("json"))?;
    } else if matches!(kind, Picker::OpenImage) {
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: w!("Image files"),
            pszSpec: w!("*.png;*.jpg;*.jpeg;*.bmp;*.webp"),
        }])?;
    }
    let dir = if initial.is_dir() {
        Some(initial)
    } else {
        initial.parent()
    };
    if let Some(dir) = dir {
        if let Ok(item) =
            SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir.as_os_str()), None)
        {
            let _ = dialog.SetFolder(&item);
        }
    }
    if save {
        if let Some(name) = initial.file_name() {
            dialog.SetFileName(&HSTRING::from(name))?;
        }
    }
    if let Err(e) = dialog.Show(owner) {
        if e.code() == ERROR_CANCELLED.to_hresult() {
            return Ok(None);
        }
        return Err(e);
    }
    let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
    let result = PathBuf::from(std::ffi::OsString::from_wide(path.as_wide()));
    CoTaskMemFree(Some(path.0.cast()));
    Ok(Some(result))
}
