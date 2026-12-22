import nativeAdapterBoundary from "./native-adapter-boundary.js";
import iconButtonNeedsTooltip from "./icon-button-needs-tooltip.js";
import sharedButtonControls from "./shared-button-controls.js";

export default {
  rules: {
    "native-adapter-boundary": nativeAdapterBoundary,
    "icon-button-needs-tooltip": iconButtonNeedsTooltip,
    "shared-button-controls": sharedButtonControls,
  },
};
