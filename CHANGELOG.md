# Changelog

All notable changes to Illuminator will be documented in this file.

This format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Move to rust version 1.100 from 1.99
- Change framework from gpui-kit to gpui
- Interface colors
- Theme handling
- Change interface font to "Source Sans 3" from "Inter".
- Sample colormaps into 4096 colors instead of 1024.
- Dark open and save dialogs, alerts and About panel (macOS) and dark title bars (Windows).
- Changed the screenshot, settings, and help buttons in the toolbar to icons instead of text.
- Opening two or more volumes at once now starts illuminator in compare layout.
- Volumes now open with a window that ignores the 0.1%th percentile of voxels on both ends of the spectrum.
- Calculating the starting window of a loaded volume now uses the middle frame if the first one is empty.
- Auto contrast (<kbd>A</kbd>) now follows the same window calculation as above.
- The sidebar histogram leaves out extreme voxels when they would squeeze the rest together.
- Reorganized the sidebar.
- Foldable sections in the sidebar.
- `-l` now links the label map to the file before it.

### Added

- gpui 0.3.0
- CAAI PET rainbow colormap (`caai-rainbow`).
- Settings window (<kbd>Ctrl</kbd>/<kbd>Cmd</kbd>+<kbd>,</kbd> or in toolbar).
- Modifiable window presets (<kbd>Ctrl</kbd>/<kbd>Cmd</kbd>+<kbd>1</kbd> - <kbd>0</kbd> or in toolbar).
- Menu bar buttons, the standard About panel + more (on macOS).
- Window menu with Minimize (<kbd>Cmd</kbd>+<kbd>M</kbd>) and Zoom (on macOS).
- Recently opened files: in File > Open Recent and the Dock icons menu (on macOS), and in the taskbar jump list (on Windows).
- Loading progress on the Dock icon (macOS) and the taskbar button (Windows) for loads that take longer than a second.
- "Show in Finder/Explorer/File Manager" button on each layer.
- Nearest-neighbor interpolation setting.
- "Sync all" button that puts all layers in world coordinates at the selected layer's position.
- Icon on layers that are not shown in world coordinates.
- Label maps can be linked to a scan so scans can be compared side by side with their own label maps.
- Sidebar toggle.
- Position, voxel, and values at the crosshair in the sidebar.
- Settings for opacity and colormap of new layers.
- Go to typed coordinates (<kbd>Ctrl</kbd>+<kbd>G</kbd>).
- Frames of 4D volumes can be typed in.
- Voxel axes and origin of the file in the layer details.

### Fixed

- Keyboard shortcuts no longer run off the bottom of the help window.
- Keyboard shortcuts no longer stop working after opening a dialog from another dialog.
- The "1 to 99 %" and "5 to 95 %" window presets are no longer far too wide on volumes with some few extreme voxel intensities.
- Tab no longer moves from a dialog to fields behind it.

### Removed

- gpui-kit
- Light "platinum" theme
- Theme switch (<kbd>T</kbd>)

## [0.2.2] - 2026-11-17

### Added

- Popup window for startup errors.

### Changed

- When opening more volumes with one already loaded, the pop-up dialouge will start at the same directory as the currently selected volume.
- Upgrade gpui-kit version from 0.8.1 to 0.9.1
- Change sidebar histogram rendering to canvas.
- Bump embed-resource, flate2, interprocess, memmap2, rustls-webpki, serde_json, and winreg versions.

## [0.2.1] - 2026-10-29

### Changed

- Update Arch packaging workflow.
- Bump gpui-kit version from 0.7.1 to 0.8.1
- Change tooltip delay from 600ms to 300ms

## [0.2.0] - 2026-10-28

### Added

- Add a time series window (<kbd>Shift</kbd>+<kbd>G</kbd>, and the button next to "Curve at cursor").
- Measure the time series at, or in a cube around the cursor ($3 \times 3 \times 3$, $5 \times 5 \times 5$ or $7 \times 7 \times 7$ voxels), or inside label map labels.
- Show the mean, minimum, or maximum of the area in each frame.
- Click or drag on the time series to go to that frame.
- Copy or save the time series as CSV with voxel count, mean, std. dev., minimum, and maximum of each frame.
- Add Arch Linux build

### Changed

- Update app icon.
- Share one window layout between the histogram and time series windows.
- Update toolbar icon behaviour.
- Major refactor of variable and function names.
- Change message when no volume is open.
- Update cache handling to delete temporary files on app close.
- Label statistics CSV is saved as `<name>_statistics.csv` instead of `<name>_stats.csv`

## [0.1.1] - 2026-10-22

### Added

- Add stale histograms while counting new frames.

### Changed

- Assume millimeters for volume geometry by default.
- Update assumeing millimeters warning to be more clear.
- Make each layer solid outside of the window by default.

### Fixed

- Fix missing title bars on Linux window managers.
- Fix mouse pointer alignment in Linux.
- Prevent that the frame number on 4D series can point past the last frame available.
- Fix header-image pairing for the Analyze format.
- Fix UI jumping when scrubbing a 4D series.


## [0.1.0] - 2026-10-19

### Added
- Initial release

### Removed
- Nothing

[Unreleased]: https://github.com/carlvillads/illuminator/compare/v0.2.2...HEAD
[0.2.2]: https://github.com/carlvillads/illuminator/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/carlvillads/illuminator/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/carlvillads/illuminator/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/carlvillads/illuminator/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/carlvillads/illuminator/releases/tag/v0.1.0
