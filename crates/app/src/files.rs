//! Choosing a file. The dialog of Windows brings dozens of libraries that never leave the memory, so it
//! opens in another process, which ends with it.
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FOS_NODEREFERENCELINKS, FileOpenDialog, FileSaveDialog, IFileDialog, SIGDN_FILESYSPATH};
use windows::core::{HSTRING, Result, w};

/// The window the dialog belongs to.
pub static OWNER: AtomicIsize = AtomicIsize::new(0);
const FLAG: &str = "--escolher-arquivo";

const PROFILE: &str = "perfil";
const PROGRAM: &str = "programa";

/// Waits for the person. A `name` asks where to save it; without one, which file to open.
pub fn choose(name: Option<&str>) -> Option<PathBuf> {
    ask(PROFILE, name)
}

pub fn program() -> Option<PathBuf> {
    ask(PROGRAM, None)
}

fn ask(what: &str, name: Option<&str>) -> Option<PathBuf> {
    let owner = OWNER.load(Relaxed).to_string();
    let mut dialog = Command::new(std::env::current_exe().ok()?);
    dialog.args([FLAG, &owner, what]).args(name);
    let answer = String::from_utf8(dialog.output().ok()?.stdout).ok()?;
    (!answer.is_empty()).then(|| answer.into())
}

/// In the other process: shows the dialog and writes the answer. `false` if this is the program itself.
pub fn serve() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(FLAG) {
        return false;
    }
    let owner = args.next().and_then(|owner| owner.parse().ok()).unwrap_or(0);
    if let Ok(path) = show(owner, args.next().as_deref() == Some(PROGRAM), args.next()) {
        print!("{path}");
    }
    true
}

fn show(owner: isize, program: bool, name: Option<String>) -> Result<String> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let kind = if name.is_some() { FileSaveDialog } else { FileOpenDialog };
        let dialog: IFileDialog = CoCreateInstance(&kind, None, CLSCTX_INPROC_SERVER)?;
        let (kind, files) = if program {
            // A shortcut goes as it is, with its own settings.
            dialog.SetOptions(dialog.GetOptions()? | FOS_NODEREFERENCELINKS)?;
            (w!("Programas e atalhos"), w!("*.exe;*.lnk;*.url;*.bat"))
        } else {
            dialog.SetDefaultExtension(w!("json"))?;
            (w!("Perfil do Umbra"), w!("*.json"))
        };
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: kind,
            pszSpec: files,
        }])?;
        if let Some(name) = name {
            dialog.SetFileName(&HSTRING::from(name))?;
        }
        dialog.Show(Some(HWND(owner as _)))?;
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0 as _));
        Ok(text?)
    }
}
