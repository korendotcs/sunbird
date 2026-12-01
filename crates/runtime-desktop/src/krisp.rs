//! Spoofs Discord's Krisp host check so noise cancellation runs in the
//! re-signed Phoenix. The real check reads the app bundle's code signature,
//! which `scripts/sunbird-macos.sh`'s ad-hoc copy fails, so the loader
//! replaces the check with one that always answers "signed by Discord".
//!
//! Reads [`macos::krisp_host_check`] from the loader's constructor, before
//! Discord's threads, like the other code patches.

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
}
