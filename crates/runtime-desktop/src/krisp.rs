//! Spoofs Discord's Krisp host check so noise cancellation runs in the
//! re-signed Phoenix. Two patches are needed:
//!
//! 1. The main binary's host check (in-memory): its `krisp_host_check`
//!    function is overwritten to always return "signed by Discord", which
//!    makes the settings UI show Krisp as available.
//!
//! 2. The `discord_media` helper binary (on-disk): it has its own signing
//!    verdict reader that reports `unsigned host` when the parent app is
//!    ad-hoc signed, which makes Krisp revert to Standard during calls.
//!    The reader is patched to always return 4 (signed), and the binary
//!    is ad-hoc re-signed.

use phoenix_hook::image::Image;
use phoenix_sigs::macos;

/// `mov x0, #verdict; ret` the host check answers with when the host is
/// signed by Discord.
pub const SIGNED: [u8; 8] = macos::NOT_ENFORCED;

/// Finds and replaces the Krisp host check, so `krisp_status` reports
/// `available` instead of `unavailable` with the reason `unsigned host`.
pub fn install(image: &Image<'static>) {
   let at = match macos::krisp_host_check(image) {
      Ok(at) => at,
      Err(err) => {
         log::warn!("krisp host check: {err}, leaving it");
         return;
      },
   };
   // SAFETY: Discord's own code, written from the constructor before it runs.
   match unsafe { image.write_code(at, &SIGNED) } {
      Ok(()) => log::info!("krisp: host check answers signed by Discord"),
      Err(err) => log::error!("krisp host check: {err}"),
   }
   patch_media_helper();
}

/// The last four instructions of `discord_media`'s signing verdict reader:
/// `ldursb w8, [x8, #-4]; cmp w8, #5; csinc w0, w8, wzr, cc; ret`.
/// The two instructions before this (adrp + add) encode the global address
/// and change across builds, so only this suffix is matched.
const MEDIA_VERDICT_SUFFIX: [u8; 16] = [
   0x08, 0xC1, 0xBF, 0x38, // ldursb w8, [x8, #-4]
   0x1F, 0x15, 0x00, 0x71, // cmp w8, #5
   0x00, 0x31, 0x9F, 0x1A, // csinc w0, w8, wzr, cc
   0xC0, 0x03, 0x5F, 0xD6, // ret
];

/// `mov w0, #2; ret`: the verdict reader answers 2 (signed by Discord).
/// The mapper turns 2 into 1, the caller keeps 1, and the handler
/// treats anything other than 2 as "no error".
const MEDIA_PATCH: [u8; 8] = [
   0x40, 0x00, 0x80, 0x52, // mov w0, #2
   0xC0, 0x03, 0x5F, 0xD6, // ret
];

/// Patches the `discord_media` helper's signing verdict reader on disk so
/// Krisp stays available during calls. Runs once per Discord update: if the
/// first 8 bytes at the matched function are already [`MEDIA_PATCH`], the
/// binary is left as-is.
fn patch_media_helper() {
   let helper = match media_helper_path() {
      Some(path) => path,
      None => return,
   };
   let mut bytes = match std::fs::read(&helper) {
      Ok(b) => b,
      Err(err) => {
         log::warn!("krisp media: can't read {}: {err}", helper.display());
         return;
      },
   };
   let Some(suffix_at) = find_pattern(&bytes, &MEDIA_VERDICT_SUFFIX) else {
      log::warn!("krisp media: verdict reader not found in {}", helper.display());
      return;
   };
   if suffix_at < 8 {
      log::warn!("krisp media: verdict reader too close to file start");
      return;
   }
   let func_start = suffix_at - 8;
   if bytes[func_start..func_start + 8] == MEDIA_PATCH {
      log::info!("krisp media: already patched");
      return;
   }
   bytes[func_start..func_start + 8].copy_from_slice(&MEDIA_PATCH);
   let tmp = helper.with_extension("patched");
   if let Err(err) = std::fs::write(&tmp, &bytes) {
      log::error!("krisp media: can't write {}: {err}", tmp.display());
      return;
   }
   let signed = std::process::Command::new("/usr/bin/codesign")
      .args(["--force", "--sign", "-"])
      .arg(&tmp)
      .status()
      .is_ok_and(|s| s.success());
   if !signed {
      let _ = std::fs::remove_file(&tmp);
      log::error!("krisp media: codesign failed");
      return;
   }
   if let Err(err) = std::fs::rename(&tmp, &helper) {
      let _ = std::fs::remove_file(&tmp);
      log::error!("krisp media: can't replace {}: {err}", helper.display());
      return;
   }
   log::info!("krisp media: patched and re-signed {}", helper.display());
}

/// Resolves `discord_media` beside the running executable.
fn media_helper_path() -> Option<std::path::PathBuf> {
   // The running executable is <bundle>/Contents/MacOS/Discord.
   // discord_media is at <bundle>/Contents/Helpers/discord_media.
   let exe = std::env::current_exe().ok()?;
   let macos = exe.parent()?;
   let contents = macos.parent()?;
   let helper = contents.join("Helpers/discord_media");
   helper.is_file().then_some(helper)
}

fn find_pattern(haystack: &[u8], needle: &[u8]) -> Option<usize> {
   haystack.windows(needle.len()).position(|w| w == needle)
}
