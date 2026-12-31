# FeatherClip changelog

## 0.9.4

- Deleting or cutting a pinned clip asks first, on every platform. On the desktop this also covers the Delete key and deleting several clips when a pinned one is among them.
- The desktop history window scrolls freely instead of card by card: a mouse wheel or a two-finger swipe (sideways or up and down) passes clips much faster, and a longer swipe goes further. The selected clip stays on screen.
- Libraries were updated to their latest versions on every platform, which closes several published security issues in the encryption and data-reading libraries. FeatherClip keeps syncing with devices on earlier versions.
- Paste with a number: hold Ctrl (⌘ on a Mac) in the history window and every clip that is fully visible shows a number, up to 9; press the number to paste that clip. Numbers that no clip shows do nothing. Plain digits still type in the search field.
- Mac and Windows: pasting waits until the app you came from is really in front again, instead of a fixed moment, so on a busy computer the paste isn't lost and doesn't go to another app. On Windows it waits for that very window or one of its dialogs. If it doesn't come back within a second, the clip stays on the clipboard and a short message by the menu bar or taskbar icon says so.
- Copies made in a RustDesk remote session stay in this computer's history and are no longer sent to your other devices. On Linux, a copy whose app doesn't say in time where it came from stays on this computer too.
- Mac: a copy that comes back through Universal Clipboard no longer moves the clip to the top or syncs it again.
- Mac: FeatherClip gives memory back after the history closes.
- Desktop: forgetting a paired device asks first.

## 0.9.3

- Android: a FeatherClip Edge panel on Samsung Galaxy phones shows your recent clips; tap one to copy it. (Samsung tablets and foldables only allow their own panels.)
- Private text stays private (and still expires) when the same text arrives from another device, and once private text is deleted or expires nothing derived from it is left behind on this device.
- Link previews skip more links that carry sign-in tokens or actions (log out, revoke, approve, delete), never follow a secure link to an insecure one, and never look up names that only exist on your local network.
- Windows: copies that password managers mark as "not for clipboard history" are recognized reliably.
- Linux: Super+V opens the history a little sooner, and a copy whose app doesn't answer whether it is a password in time is kept as private text instead of ordinary history.
- Android: private text can't be opened in Edit, the Edge panel needs the phone unlocked to copy private text, one-time codes are no longer read from notifications once the SMS permission is turned off, and nothing is copied to a new phone by Android's phone-to-phone transfer. Settings now describes accurately what happens to sensitive text and what background capture can see.
- Faster copying with a long history: checking for a repeated copy no longer reads every clip.
- Faster and lighter: images received or copied are checked before the history is locked, sync saves its progress once per batch instead of once per clip, and connections use fewer packets and threads.
- Link previews read only the top of a page, files saved from other devices get names that are safe on every system, and one-time codes are found more precisely (web codes need a real site name, negative numbers are skipped).
- Pairing: refusing a device counts like a wrong code, so a device can't keep asking. Settings › Security describes pairing and network discovery accurately.
- Desktop: private text opens read-only, and its window closes when the text expires.

## 0.9.2

- Android 17: Copy one-time codes works again. Android 17 holds back text messages with a code for hours from apps built for it, so codes never reached FeatherClip; now they're copied the moment the text arrives. Codes sent as chat messages in Google Messages (RCS, like Google's own verification codes) are copied too; this needs Settings › Background capture. When a message has other numbers too (the sender's number, an amount, a date, a phone number, a card ending or an order number), only the code is copied, and "promo code" or "zip code" messages are left alone.
- Notification sound: Settings › Notification sound lets you pick the sound played when a clip arrives from another device, and hear each one first. Seven sounds, all soft; the new default is Low duet. The original chime is still there as Classic chime.
- Linux: the history window slides up and down smoothly at your screen's refresh rate (60, 120 Hz or more). GNOME Shell now animates the slide; log out and back in once after updating so it loads the new FeatherClip Integration.
- Linux: after restarting itself to match the pointer size, FeatherClip keeps its name in process lists.

## 0.9.1

- Private text stays private: deleting or expiring a password or one-time code that never left this device no longer tells your other devices anything about it, and private text is never searchable, also after editing it or copying it again as private.
- Windows: passwords and other private text no longer appear in Windows' clipboard history (Win+V) or the cloud clipboard, and are cleared from the clipboard when their time is up.
- Windows: Work over administrator windows now runs a copy of FeatherClip in Program Files, which other programs can't change. After an update Windows asks once to refresh that copy.
- Faster history: opening, searching and filtering read only the clips on screen, and searching no longer wakes sync.
- Sync: an interrupted sync still shows what arrived and removes deleted files; a clip's contents are read only when the other device needs them.
- Battery: fewer wakeups on Windows and macOS while idle, private text expiry without a timer every few seconds, and the internet relay stops trying all the time when a paired device has been off for a while.
- Android: private text also expires on time when the phone was asleep, an edited link shows its new preview, images scrolled back into view appear at once, and a failed English OCR download is tried again.
- Desktop: rows with a long description (Security, Libraries, Settings) grow to fit it at any window size, so their text no longer runs into the next row.
- Linux: the pointer over FeatherClip no longer stays too small when FeatherClip starts at login before GNOME has set the display scale.

## 0.9.0

- Windows (Arm64, Windows 11): first build of the app, same interface as Linux and macOS. Clipboard history, paste into the previous app, Win+V opens the history (like Super+V on Linux; it takes over from Windows' own clipboard history while FeatherClip runs, and can be changed in Settings › Shortcuts, where a switch gives Win+V back to Windows), Esc or a click outside closes it, the history opens over the taskbar, drag clips out into other apps (text, images as PNG files, files), tray icon in the top-bar style that follows a light or dark taskbar (click to open or close the history, right-click for the menu), start at sign-in, pairing and sync, text recognition in images with Windows' own OCR, Add file and the sync chime. Comes as an installer that needs no admin rights, or as a portable zip. Settings › Shortcuts › Work over administrator windows (off by default) lets Win+V and paste work while an app running as administrator is in front: Windows asks for admin approval once to set it up, and FeatherClip then starts with admin rights through a scheduled task.

- Pairing spreads: when A is paired with B and B then pairs with C, A and C find each other and sync too. A device you forget stays forgotten (only pairing with it again brings it back).
- Passwords and other private text: text that password managers and apps mark as private is now kept, hidden as dots in the history and never searchable. New settings under Settings › Passwords and other private text: Sync private text (off unless you turn it on) and Keep private text for 1 minute, 5 minutes, 1 hour, 1 day or always. When the time is up it is removed from the history on every device, and from the clipboard if it is still there.
- Android: Copy one-time codes (Settings, off by default). A code in a new text message ("482913 is your verification code") goes to the clipboard as private text for 10 minutes, then disappears. Only the code is kept, never the message.
- Join a device: a redesigned, compact dialog with larger code boxes.
- The logo next to the name is the menu bar icon, in the same style as the other icons.
- The main window can no longer be made so small that text is cut off (at least 680 × 660). Settings with many choices put them on their own line.

## 0.8.0

- Desktop: the interface and app logic moved into a part shared by every desktop platform, in preparation for the macOS app. Nothing changes on Linux.
- The logo in the sidebar is sharp on high-resolution screens.
- macOS: first build of the app. Clipboard history, paste into the previous app, hold ⌘V to open the history (hold time 300 ms to 1 s in Settings › Shortcuts), menu bar icon (click to open or close the history, right-click for the menu), launch at login, text recognition in images (Apple Vision), Add file, the sync chime, and dragging clips into other apps. The history window slides smoothly. Packaged as a disk image.
- Emoji and symbols: search them by name, a "Most recent" first row (switch in Settings › Search window), the grid full width on regular screens and the middle third on ultrawide ones, and symbols ordered Math, Fractions, Arrows, Units, then the rest.
- History window keyboard: typing, Up or Shift+Tab work in the search (Left, Right, Home and End move the cursor there, however long you pause); Down or Tab go to the clips, where Left and Right move between clips and Home and End jump to the first and last. Return pastes, Escape clears the search and then closes.
- History window: filter by Files; Copy text reads an image again more thoroughly when no text was found; no circle behind the logo.
- New pairing. The Pairing page shows an 8-character code (ABCD-1234) and the same code as a QR code, valid for 30 seconds; after that a refresh button in the middle of the QR code shows a new one. On the other device, Join a device asks for the code, finds the device on the local network (or over the internet when Sync over the internet is on), and the first device asks "Allow … to connect?". There is no address to type any more. A phone can show a code or join. Devices on 0.7.2 or older cannot pair with 0.8 (update both), but devices already paired keep syncing.
- Holding Delete or Backspace in the history window removes clip after clip, skipping pinned clips (macOS and Linux).
- Emoji and symbols: hovering one shows its name.
- Add file: choose several files at once, each becomes its own clip (Linux, macOS, Android).
- Linux: an image dragged from the history into a folder, or copied from FeatherClip and pasted there with Ctrl+V, is saved as "Screenshot <date> <time>.png" instead of "Pasted image.png". While a file manager is in front, FeatherClip offers a copied image as that file only; other apps still get the picture. Needs the updated GNOME extension, which loads after logging out and back in.
- Android: opening the menu moves the history to the right along with it, instead of covering it.

## 0.7.2

Security and reliability fixes from two independent reviews.

- Images are checked before decoding: anything larger than about 12.5 megapixels (48 MiB in memory) is refused instead of filling memory, on every path (clipboard, sharing, sync, OCR).
- Android: sharing to FeatherClip still adds the item straight away, but an image is only read when the sharing app granted access to it, so no app can make FeatherClip copy photos it cannot read itself. Shares are handled off the main thread.
- Android: each Open image gets its own link, so a viewer cannot read a later image with the same name. FeatherClip's file sharing is limited to Download and Documents (the save-folder choices) and its own cache.
- Android: Open image works on Android 12 (the app picker used newer system calls).
- Android: adding a file stops at the size limit even when the source app does not say how big the file is.
- Pairing can no longer be closed by a few junk connections from the network: each attempt still gets a new code, a failed attempt makes the next one wait 2 seconds, and pairing closes after 20 failed attempts.
- Beacons: forged packets can no longer stop real devices from being found, and an address heard in a beacon is only kept after an encrypted connection there succeeds.
- Internet sync: limits on connections and streams per device, a handshake timeout, and starting the relay no longer holds up incoming connections.
- Cleanup and Clear unpinned run as one database transaction, so a clip pinned meanwhile is never deleted.
- Received files are saved without ever replacing an existing file, and partial downloads are private to you.
- Sync ignores a paired device whose clock is more than a day ahead until it is corrected.
- Less battery use: no beacon wakeups five times a second when nothing is paired, connection attempts stop once one address answers, and the desktop's online-status and pointer checks only run while needed.
- Desktop: viewer copies of opened images expire while the app runs and are cleared at start-up. After a package upgrade, the automatic pointer restart starts the new version.
- Library check: HTTPS only, to its three known hosts, with one overall time limit.
- Removed unused icons, two stray Android libraries (1.1 MB smaller APK) and two unused Android permissions.

## 0.7.1

- New icon, from the One UI 9 artwork: the app icon (launcher, window, About) and a matching white mark in the top bar (GNOME top bar, Android status bar and themed icons).
- About starts with a short explanation of what FeatherClip is.
- Cleanup can remove clips on your other devices too (Settings › Storage › Remove cleaned-up clips on other devices, off by default). It applies to automatic cleanup and to Clear unpinned. Saved files are only ever cleaned up on the device that holds them.
- The Updates page and update checks are gone: FeatherClip is installed and updated through app stores and package managers.
- Android: Import and Export are gone from Settings › Storage.
- Android: Open image asks which app to use, with Just once and Always. Settings › Open images with shows the app chosen with Always; tap it to be asked again.
- Desktop: the emoji and symbol pickers open and scroll quickly (only the rows on screen are drawn).
- Desktop: Open on an image works with sandboxed image viewers such as Loupe (the copy now lives in ~/.cache/featherclip/open instead of /run/user, which their AppArmor profile blocks).
- Desktop: the pointer no longer shrinks over FeatherClip. At login FeatherClip waits for GNOME's scaled pointer size, and if the desktop's pointer size changes later (display scale, monitors) it restarts itself in the background the next time its windows are closed.

## 0.7.0

- Sync works in more places. Paired devices tell each other all their addresses (home Wi-Fi, Tailscale and others) and try them all at once, so turning Tailscale off on the same Wi-Fi no longer stops sync.
- Sync over the internet: when no network path reaches a paired device (for example the phone on mobile data and the laptop on Wi-Fi), FeatherClip connects through public relays, using a direct path through the routers when one opens. Clips stay end-to-end encrypted with the keys from pairing. It is on by default; turn it off in Settings › Sync.
- Devices show as online only while they really answer. Desktop: the Devices page shows each paired device as online or offline (and since when), with its own icon.
- About › Libraries: a Check for updates button compares the libraries with the newest releases on crates.io and Maven.
- The arrival sound stays silent while Do Not Disturb is on (Android: also in silent and vibrate mode; desktop: GNOME and freedesktop Do Not Disturb).
- Emoji: 1,180 emoji, all drawn in colour. Emoji that some desktops draw in black and white are gone.
- Desktop: Open on an image opens it in the default image app, named after the clip.
- Desktop: images dragged into a folder keep their name ("Screenshot <date> <time>.png" or the original file name) instead of "Pasted image.png".
- Desktop: no gap between the search window and the bottom of the screen with fractional scaling.
- Android: the history is a grid, two columns folded and three unfolded, using the whole inner screen.
- Android: long-press an image and choose Open image to open it in another app (the system asks which one).
- Android: deleting the clip that is on the phone clipboard clears it there too, so the keyboard and Edge panel stop offering it (Settings › Clipboard › Clear clipboard on delete, on by default). Samsung's own clipboard history is private to the system and cannot be changed by other apps.
- Uses less battery and memory: fewer network wakeups (address checks every 15 seconds, beacons only when needed), no Wi-Fi multicast lock on Android, no background refresh while the app is hidden, and smaller image thumbnails.

## 0.6.0

- Pair by scanning the QR code: the other device then shows a 6-character code for 30 seconds, and typing it completes pairing. The code is checked with SPAKE2, so it never crosses the network and cannot be guessed offline. Three wrong codes close pairing. On a computer, Join a device takes the address shown under the QR code.
- Accept new devices only while the Pairing screen is open, one at a time.
- Remove nearby discovery and pairing requests: FeatherClip no longer announces itself or answers searches on the network. Paired devices follow each other to new addresses with a private beacon that only they can read.
- New icon, used everywhere.
- Search window: the app mark sits in the left corner and a clearer Settings button in the right corner. The type filter lives in the search field (magnifier ▾). One + button adds pictures and files; pictures become image clips and anything else a file clip.
- The search window sits flush with the bottom of the screen, and a dragged clip keeps its outline for the whole drag.
- Images dropped into a folder keep their original file name when they were added from a file, and are named "Screenshot <date> <time>.png" when they came from the clipboard.
- Settings: Shortcuts moves into Settings, and Port and a new "Sound when a clip arrives" switch (with a short chime) sit directly in Settings. The Recording and Sync pages, the font choice and the per-network discovery choices are gone: the clipboard of every app is always recorded and link previews are always on.
- About › Security explains how FeatherClip protects your clips, and About › Libraries lists the libraries in this build and whether they were the newest when it was built.
- New images are read with OCR automatically. On Android the English language pack is downloaded the first time it is needed.
- Android: new screenshots can join the history automatically (Settings › Add screenshots, off by default; asks for access to photos).
- Remove leftover migration code for earlier package names.

## 0.5.0

- Add FeatherClip for Android (Galaxy Z Fold 7 cover and inner screens), macOS on Apple silicon, Windows on Arm and Linux on Arm.
- Rebuild sync on clip state: every paired device converges on the same history, including pins, edits and deletions, in both directions. Relayed clips stop when a device already has the newest state, so a clip never loops or turns into duplicates.
- Deliver everything a device missed while it was offline as soon as it is back, on either side.
- Give every clip a content-derived identity and merge equal clips that arrive from different devices, including text with different line endings and the same picture in another image format.
- Always sync text, links, HTML and images, always relay to the remaining paired devices and always place received clips on the clipboard. Remove the sync type, relay and receive-to-clipboard settings.
- Add file sync. Files join only through + › Add file, never through copy or cut. Choose the save folder (Downloads/FeatherClip by default) and a size limit of up to 512 MB per file. Transfers resume after interruptions and are verified before they are saved. Deleting a file clip deletes the saved file on every device.
- Find files from the search bar by name and type, and by contents for text-based files.
- Pair with a 12-character code or by scanning the QR code on the Pairing page.
- Android: record copies from other apps in the background through the Accessibility service, keep syncing with a foreground service and start after a reboot.

## 0.4.5

- Keep the original grab point under the pointer as the dragged clip shrinks, even at the edge of the screen.
- Thicken the outline on selected history cards.
- Match the GNOME pointer size and theme on scaled Wayland displays by using the desktop’s XWayland cursor settings. Use the logical GNOME cursor size for native Wayland windows.
- Keep text and images carrying the password manager exclusion hint out of history and sync. A later regular copy of the same content can still be recorded.
- Skip link previews for URLs that may contain secrets or trigger actions, including password reset, sign-in and unsubscribe links. Apply the same checks to redirects and preview images. Restrict requests to web ports and enforce download limits.
- Limit each network address to two queued or active incoming connections. Reject device names with control characters or bidirectional overrides.
- Overwrite deleted clips in the SQLite file and trim the write-ahead log to 8 MiB after checkpoints.
- Use clipboard change notifications on Wayland where XWayland is available and poll less often while idle. Suspend monitoring while recording is off and skip the pause-time clipboard contents when recording resumes.
- Wake the sync retry worker when retries are enabled and missed clips are queued. Resume queued retries at startup and back off from 8 seconds to one minute while a device stays offline.
- Free history cards and preview images when the dock or clip detail window closes. Check for outside clicks at 20 Hz while keeping the slide animation smooth.
- Update the GNOME extension to version 10 and cache FeatherClip’s D-Bus owner to avoid blocking Shell lookups during drags.
- Use smaller SQLite page caches and a read-only preview connection, cache settings queries, and return SQLite memory after storage cleanup. Reuse HTML selectors and keep at most eight link previews in memory.
- Ignore unrelated discovery packets and cache the network interface list for five seconds.
- Restrict the device key file, storage pointer and SQLite rollback journal to the current user. Write the storage pointer atomically.
- Update Slint to 1.19.1 and refresh compatible dependencies.
- Disable unused zbus features and drop Tokio and Mio from native Linux builds. Narrow the dependency audit’s unmaintained-crate checks and quote process IDs in the preview installer.

## 0.4.4

- Apply the desktop pointer as soon as a FeatherClip window opens. Follow the desktop cursor size and theme on X11 and XWayland.
- Apply GNOME light and dark appearance changes immediately when the app uses System mode.

## 0.4.3

- Record text copied again from another application after OCR, including a selection that matches the complete recognized text.
- Use multiple OCR language packs in priority order for both manual recognition and automatic image indexing.
- Raise history scroll sensitivity slightly and make it adjustable under Appearance.
- Replace text at the top left of history with a subtle blue feather.

## 0.4.2

- Strengthen the white top-bar icon outlines and increase the minimum cursor size.
- Clear the clipboard search with Escape and show tooltips on the history toolbar.
- Add more emoji and symbols, including more math symbols. Paste characters without adding them to history.
- Copy text recognized from an image directly to the clipboard without adding a history entry.
- Remove the manual sync menu and always relay newly received clips to the remaining paired devices.
- Select multiple history clips with Ctrl or Shift and delete the selection together.
- Rename this device and update its name on the local network.

## 0.4.1

- Restyle shortcut capture with Cancel and Confirm. Confirm without pressing a combination to clear the binding.
- Brighten the tray icon and use the desktop cursor theme with a larger minimum cursor size.
- Cancel drags with Escape on X11 and GNOME Wayland. Animate preview scale and opacity as the history dock slides away.
- Round clip corners through the card and drag preview and reduce clip headers from 64 px to 48 px.
- Replace tags and favorites with pins. Previously protected clips become pinned when the local history is upgraded.
- Add an image picker, emoji and symbol panels, and a clipboard button to go back to history.
- Give Add device manually room for its full label and add inset separators to settings cards.
- Preserve SQLite locks while restricting history-file permissions, so settings survive reopening history for previews.

## 0.4.0

- Update portal, D-Bus, X11, QR code, HTML parsing, network interface, and hashing dependencies. Keep Slint and its Fontconfig integration on their compatible versions.
- Bound each sync connection to 10 seconds for handshakes and 120 seconds for transfers, with a three-second timeout for individual socket operations.
- Reply to UDP discovery probes only from selected local networks.
- Restrict clipboard databases and their SQLite side files to the current user. Disable trusted schemas and enable SQLite fast secure deletion.
- Disable proxies and curl redirects for link previews. Require TLS 1.2 or later for HTTPS and validate each redirect destination before fetching it.
- Enable release overflow checks and link-time optimization. Remap build paths and support fixed timestamps in Debian packages.
- Add a dependency audit policy for Linux ARM64 and AMD64.

## 0.3.9

- Show a translucent preview while dragging history cards. Slide history away on exit and paste at the drop point on X11 and GNOME Wayland.

- Use FeatherClip identifiers for the package, launcher, profile, shortcuts, and GNOME integration. Migrate existing profiles and desktop preferences.

- Remove the Bold top bar icon setting and always use the supplied SVG artwork.

## 0.3.8

- Use the supplied feather-and-clipboard SVG for the top bar and fallback system tray.

## 0.3.7

- Brighten the white feather-and-clipboard top-bar icon and offer a bolder outline.
- Add a keyboard shortcut editor for clipboard history with a Super+V reset.
- Put Devices, Pairing, Shortcuts, OCR, and Settings at the top of the sidebar. Remove Import and Export from the interface.
- Copy portable app settings from the device that supplies the code on first pairing.

## 0.3.6

- Rename the Linux app to FeatherClip and give it a feather-and-clipboard launcher icon.
- Enlarge the GNOME top-bar icon, tighten its hover highlight, and use a feather-and-clipboard outline.
- Toggle clipboard history with a left click on the top-bar icon. Right click opens the menu.
- Remove the link-preview proxy setting.

## 0.3.5

- Restyle OCR and Sync with grouped settings, aligned labels and values, and a Linux sans-serif default.
- Open manual pairing in a centered dialog with separate device address, port, and pairing-code steps.
- Accumulate small wheel movements and limit repeated scroll events so the history dock advances one card at a time.

## 0.3.4

- Add an Automatic OCR switch in the OCR screen. Index text from new images locally on a single background worker and show matches as the original image clips.
- Turning Automatic OCR off clears pending jobs. Previously indexed images stay searchable.

## 0.3.3

- Remove the Paste Panel and its shortcut. Left-click the top-bar icon to open history and right-click to open its menu.
- Simplify pairing to the QR code. Select the QR code to copy the pairing code for manual entry.
- Remove the latest-image button from OCR. Image cards still offer Extract text in their context menu.

## 0.3.2

- Match GNOME's pointer size on XWayland by applying the compositor's X11 scaling factor before the app opens its windows.
- Document how to verify automatic clipboard sync and test a clip with Sync to.

## 0.3.1

- Apply the selected history height before opening the dock and keep the dock inside the active display. Render only visible cards to prevent crashes at high display scaling. Save the slider value when released.
- Remove the search, notification, and pin icons from the main header. Remove Language and About from Settings and keep About in the sidebar.
- Replace Extension with a dedicated OCR screen. Move the link preview proxy to Recording.
- Offer downloadable Chinese (Simplified), Portuguese, Spanish, English, Russian, and French OCR models. Verify the downloaded models and run recognition locally.
- Save recognized text as a searchable clipboard clip and refresh an identical existing clip. Image-card OCR keeps the history dock open.
- Remove Source control. Clipboard monitoring observes the system clipboard across apps.
- Allow editing the sync and discovery port. Validate it before saving and use it on the next launch. Explain what Clipboard relay does in Settings.
- Display the Native release history in the app and ship the changelog with the package.
- Bound OCR download and recognition work and validate OCR image dimensions. Write paired-device state atomically using private temporary files. Apply discovery preferences before starting the listener.

## 0.3.0

- Add light, system and dark themes, font selection, a history height slider, and a monochrome top-bar icon option in Appearance.
- Add a five-minute expiry to pairing QR codes and an option to let nearby devices request the pairing screen.
- Add discovery interface selection, encrypted sync status, per-type sync controls, a clip size limit, reconnect retry, writing incoming clips to the clipboard, and opt-in clipboard relay.
- Show storage counts and sizes by type, an All/Tagged filter, clear untagged history, and add controls for retention, storage limits, and profile relocation.
- Add a clipboard card context menu with Copy, Cut, Edit, Extract text for images, Tags, Favorite, Sync to a selected device, and Delete.
- Persist clip tags and include them in backup and restore. Protect tagged and favorited clips from automatic cleanup.
- Add HTTP(S) proxy configuration for link previews and an English OCR settings screen.

## 0.2.3

- Give the Linux main window a native, movable window frame with the desktop's rounded corners.

## 0.2.2

- Delete the selected clip with Delete or Backspace outside search.
- Add Launch at startup and a black-and-white top-bar icon option.
- Remove the stray settings row divider and the Paste actions group from Shortcuts.
- Remove MCP, command line, and Plugins entries from Extension.

## 0.2.1

- Fetch a link page's title, preview image, and description for its history card.
- Keep styled selections as plain text and reserve HTML for literal markup. Preserve URLs as links.
- Generate a QR code for device pairing.

## 0.2.0

- Search for nearby devices, add devices manually, pair with a code, and sync supported clipboard types between Native installations.
- Run local English OCR on images.
- Use the mouse wheel to walk history and stop at either end.

## 0.1.9

- Improve paste into native Wayland browser and App Center fields on GNOME.
- Send Ctrl+Shift+V to recognized terminals. Extend desktop integration support through GNOME 51.

## 0.1.8

- Bundle the FeatherClip Native Integration GNOME extension. Use the display with the focused field and restore that field for paste on Wayland.

## 0.1.7

- Refine the search caret and arrow-key behavior and paste back into the previous window.
- Make keyboard access opt-in for automatic paste on general Wayland desktops.

## 0.1.6

- Add keyboard and pointer handling for the history dock, Escape and outside-click dismissal, and drag-to-paste support where the desktop permits it.
- Keep the clipboard feature limited to text, links, HTML and images.

## 0.1.5

- Improve GNOME Super+V shortcut registration and handling of a stale shortcut.

## 0.1.4

- Refine the bottom dock layout from the macOS reference and improve search-window keyboard handling.

## 0.1.3

- Register Super+V as a GNOME custom shortcut for Wayland and report conflicts with existing bindings.

## 0.1.2

- Move history to a bottom dock, add the slide animation, and keep it above desktop windows.

## 0.1.1

- Add a top-bar tray entry, make the main window movable, and set Super+V as the history shortcut.

## 0.1.0

- Release the initial Ubuntu ARM64 preview in Rust and Slint with searchable local SQLite FTS5 history.
- Include English-only Devices, Settings, and clipboard views with image, plain text, HTML and link support.
