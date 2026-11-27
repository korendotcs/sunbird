// @description Shows channels you can't view in the channel list, behind a lock (macOS, after a restart)
// @version 0.1.0
// @author koren

const { ui } = phoenix;

if (ui.showHiddenChannels) {
  ui.showHiddenChannels(true);
  phoenix.onUnload(() => ui.showHiddenChannels?.(false));
} else {
  phoenix.log.warn("show-hidden-channels needs Desktop Phoenix on macOS arm64");
}
