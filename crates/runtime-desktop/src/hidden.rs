//! Shows channels the user can't view in the channel list, behind a lock.
//!
//! The branches are rewritten from [`crate::prepare`], before Discord's
//! threads run, because swapping a `tbnz` under a running thread is not one of
//! arm64's safe concurrent code changes. A plugin opts in for the next launch
//! with `phoenix.ui.showHiddenChannels`, which writes [`FLAG`] in phoenix's
//! home.

use std::{
   path::{
      Path,
      PathBuf,
   },
   sync::OnceLock,
};

use phoenix_hook::image::Image;

const FLAG: &str = "show-hidden-channels";

static HOME: OnceLock<PathBuf> = OnceLock::new();

fn flag() -> Option<PathBuf> {
   HOME.get().map(|home| home.join(FLAG))
}

/// Patches the channel list's `VIEW_CHANNEL` branches when a plugin opted in
/// on the last run.
pub fn install(image: &Image<'static>, home: &Path) {
   let _ = HOME.set(home.to_owned());
   if !flag().is_some_and(|flag| flag.exists()) {
      return;
   }
   let sites = match phoenix_sigs::macos::show_hidden_channels(image) {
      Ok(sites) => sites,
      Err(err) => {
         log::warn!("{err}, hidden channels stay hidden");
         return;
      },
   };
   for (pc, b) in sites {
      // SAFETY: Discord's own code, written from the constructor before any
      // of its threads run it.
      if let Err(err) = unsafe { image.write_code(pc, &b.to_le_bytes()) } {
         log::error!("show hidden channels @ {pc:#x}: {err}");
         return;
      }
   }
   log::info!("show hidden channels: on");
}

/// Turns the patch on or off for the next launch.
pub fn set(on: bool) -> Result<(), String> {
   let flag = flag().ok_or_else(|| "phoenix has no home yet".to_owned())?;
   let result = if on {
      std::fs::write(&flag, b"")
   } else {
      match std::fs::remove_file(&flag) {
         Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
         other => other,
      }
   };
   result.map_err(|err| format!("{}: {err}", flag.display()))
}
