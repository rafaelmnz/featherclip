# FeatherClip

The native Linux interface preview is written in Rust and Slint. It uses SQLite (bundled by `rusqlite`) and an FTS5 index for clipboard history.

Run from this directory with a current stable Rust toolchain.

```sh
cargo build --release --locked
cargo test --release --locked
target/release/featherclip
```

On Ubuntu the system font and window libraries are provided by the package dependencies. Set `FEATHERCLIP_DATA_DIR` to use an isolated directory for testing. By default, the app stores native clipboard history under `$XDG_DATA_HOME/featherclip` or `~/.local/share/featherclip`.


When upgrading an earlier native preview, quit the running app before launching the new package. FeatherClip migrates the existing profile on first launch and reuses its paired-device keys. On GNOME, sign out and back in to load the renamed extension.

- Toggle the bottom history bar with Super+V. On GNOME with FeatherClip Integration enabled, left-click the top-bar icon to toggle history and right-click it for the menu. Other desktops use their StatusNotifierItem host to handle tray clicks.
- On GNOME, FeatherClip installs or repairs its Super+V custom shortcut when the app starts. Launch it once after an update to refresh the saved command. GNOME's default notification shortcut remains available on Super+M. Manage the FeatherClip binding under Settings → Keyboard → Custom Shortcuts. On other Wayland desktops, the app requests Super+V through the Global Shortcuts portal.
- Open **Shortcuts** and select **Show or hide search window** to record a new key combination. Confirm without recording a combination to clear the shortcut. GNOME and X11 apply changes immediately. On other Wayland desktops, restart FeatherClip so it can request the shortcut from the desktop portal.
- The dock opens at the bottom of the monitor with the focused window. If FeatherClip cannot identify the focused window, the mouse pointer determines the monitor.
- Double-click a history card or select it and press Enter to paste into the original window after the dock slides away. Recognized terminal apps receive Ctrl+Shift+V.
- On GNOME Wayland, enable the **FeatherClip Integration** extension bundled in the Debian package. Sign out and back in so GNOME discovers the extension, then enable it in Extensions or run `gnome-extensions enable featherclip@featherclip.local`. FeatherClip uses the extension for focused-window placement and paste. X11 and XWayland windows also support automatic paste through X11.
- On other Wayland desktops, use Settings → Recording → Automatic paste in Wayland apps to grant keyboard access for the current FeatherClip session. FeatherClip copies the clip for Ctrl+V if it cannot paste automatically.
- Press and hold a history card to drag it. The click-through preview smoothly shrinks and fades as the dock slides away. Press Escape to cancel the drag on X11 or GNOME Wayland. On X11 and GNOME Wayland with the integration enabled, release over a field to focus it and paste the clip. Other Wayland sessions with XWayland use native drag-and-drop for supported destinations. The right-click menu offers Copy, Cut, Edit, Pin, Unpin, and Delete. Ctrl-click toggles clips in the selection. Shift-click or Shift-arrow selects a range. Delete removes the selected clips. Pinned clips stay to the left and resume their chronological position when unpinned. Image cards also offer Copy text.
- Select the plus to add a PNG, JPEG, or WebP image through the file picker. Use **Emoji** or **Symbols** to insert a character into the previous app and the clipboard button to return to your clips.
- Arrow keys and the mouse wheel move through the cards and stop at the first and last entries. A mouse-wheel notch steps one card. Smooth scroll accumulates small movements before stepping. While editing search, Left and Right move one character at a time. Hold Ctrl to move by word, or use Up and Down to reach the start and end. After 500 ms without typing or arrow-key movement, the arrows return to card navigation. Escape leaves the search first. Escape from the cards or a click outside closes the dock.
- Press Delete or Backspace to remove the selected history card. While editing search, both keys edit the query.
- Enable **Launch at startup** in Settings to start FeatherClip in the background when you log in.
- With monitoring enabled, the app captures from the system clipboard across apps. It captures plain text and links from styled selections, keeps literal HTML markup as code, and supports PNG images. Link cards load the page title and available preview image or description. Manage link previews under Settings → Recording.
- Check the built-in SQLite runtime with `featherclip --check-db`. Search from the command line with `featherclip --search QUERY`.

Open **Devices** and refresh **Nearby devices** to find other FeatherClip installations on the same IPv4 network. Discovery checks the default port (24940) and the local sync port. Set a custom port in **Settings → Sync → Port**, then quit and reopen the app. To reach a device on a different custom port or refresh a paired device's changed endpoint, open **Add device manually**, enter its address and port in the separate fields, then confirm and use a fresh pairing code.

On the other device, open **Pairing**. Scan or select the QR code to copy the code, then enter it within five minutes to pair. Clipboard updates of enabled types are automatically sent to paired devices while FeatherClip is running. Relay is off by default. Turn it on to forward newly received clips to the current device's other paired devices. Each hop uses authenticated Noise encryption over TCP with ChaCha20-Poly1305. Device discovery uses UDP and carries device metadata. Local SQLite history is stored without encryption. Pairing and sync require FeatherClip on both devices.


On first pairing, the device that enters the code copies portable preferences from the device that issued it. These include appearance, recording, sync, OCR, and storage limits. Shortcuts, startup behavior, storage paths, network ports, and permissions are configured locally. If the OCR model is missing, download it in **OCR**. Pairing with older releases still works and uses the current device’s settings.

To test sync, check that both devices list each other as paired, **Clipboard monitoring** is on at the sender, and **Text** sync is on at both ends. Copy a new phrase in another app on the first device. Open history with **Super+V** on the other device and search for the phrase. Repeat with a different phrase in the other direction. The clip should appear in history even if **Write received clips to clipboard** is off. Newly received clips are relayed to the remaining paired devices. To rename a device, open its card under **My devices** and save a new name.

For local image text recognition, right-click an image in history and choose **Copy text**. In **OCR**, enable multiple language packs and use the arrow buttons to set their priority. Available packs include Chinese (Simplified), Portuguese, Spanish, English, Russian, and French. The Debian package also provides the system English model. FeatherClip copies the recognized text to the system clipboard without adding a history item. Copying the text again from another app records it normally.

Turn on **Automatic OCR** in **OCR** to make new images searchable by the words they contain. It uses the selected recognition language and processes one image at a time. Search results open the original image clip. The text is indexed locally. Turning the setting off clears pending work and keeps text already indexed.

See [the native changelog](CHANGELOG.md) for release notes.

The Storage screen shows counts and sizes per clipboard type and can clear unpinned clips. Age and size cleanup preserve pinned clips. Directory changes take effect on the next launch after copying the active profile.

To create an ARM64 package, first build for `aarch64-unknown-linux-gnu` with a compatible ARM64 C compiler and linker. Then run `./package-deb.sh` on a system with `dpkg-deb` and `readelf`. To package an x86-64 host build, run `./package-deb.sh target/dist amd64`.

For release builds, remap the source, registry, and toolchain paths before compiling. Run this from the directory containing `Cargo.toml`.

```sh
registry_src="${CARGO_HOME:-$HOME/.cargo}/registry/src"
rust_sysroot=$(rustc --print sysroot)
RUSTFLAGS="--remap-path-prefix=$PWD=/src --remap-path-prefix=$registry_src=/registry --remap-path-prefix=$rust_sysroot=/rust --remap-path-prefix=/rustc=/rust" \
    cargo build --release --locked
```

Material icons are from Google's Material Design Icons project and are distributed under the license in `ui/icons/LICENSE`.
