# Open questions and unverified assumptions

Each item is marked:
- **[verify]**: an Apple or Tauri behaviour I could not confirm from official docs or source. Check it on a device or with the SDK.
- **[decide]**: a product or security decision that is yours.
- **[gap]**: known missing functionality.

What I could check: Tauri 2.12.5, tauri-runtime-wry 2.12.3, wry 0.57.1 and objc2-web-kit 0.3.2
**source code** (vendored by cargo); Apple's "Preparing your app to be the default web browser"
page (via its JSON endpoint); the Tauri v2 capability reference. What I could not check:
webkit.org was unreachable from this environment (network policy), Apple's JS-rendered
API pages, and anything that needs macOS, Xcode or an iPad. **Nothing has been built for, or run on,
iOS.** The Rust compiles and clippy-checks for `aarch64-apple-ios` against the objc2 bindings
(`scripts/check-ios.sh`), with a stub C compiler and no SDK.

## Build and platform

1. **[verify] Hand-written `WKWebView` binding.** `crates/snorkle-content/src/ios/bindings.rs`
   declares selectors and return types by hand, because objc2-web-kit 0.3.2 binds `WKWebView`
   from the macOS SDK only. A wrong signature is undefined behaviour. Check every entry against
   `WKWebView.h` in the iOS 26 SDK. The same applies to delegate method signatures in
   `delegates.rs`, which are registered by raw selector.
2. **[verify] OS patch table.** As of 2026-10-29 I found iPadOS 27.0 (released 2026-09-14) and
   26.6.1 (2026-08-17) as the newest security releases. I could not find October 2026 releases.
   `os::LATEST_KNOWN_PATCH` must be updated for every Apple security release; consider
   automating it as a release checklist item.
3. **[verify] Memory budget and maximum live tabs.** 2/3/4/6/8 live views by RAM tier and a
   10-minute background TTL are starting targets, not measurements. See `PERFORMANCE.md` for the
   hardware test plan.
4. **[verify] ProMotion frame rate.** Not measured. Whether `requestAnimationFrame` in a
   third-party WKWebView runs above 60 Hz on ProMotion iPads is unknown. `tests/device/raf-probe.html`
   is the harness.
5. **[verify] Tauri iOS integration points.** Assumed from source reading, not observed:
   (a) `setup` runs on the main thread after the `main` window exists;
   (b) `UiKitWindowHandle.ui_view` is the root view wry adds the chrome WKWebView to, so our
   containers added later sit above it in z-order;
   (c) sync Tauri commands run on the main thread on iOS;
   (d) `emit_to("main", …)` reaches `event.listen` in the chrome.
6. **[verify] WebKit commit semantics.** The address-bar guarantee relies on these:
   `didCommitNavigation` is main-frame only and `WKWebView.URL` read there is the committed
   document URL; KVO URL changes outside a provisional navigation are same-document; and
   `decidePolicyForNavigationAction` is (or is not) called for `javascript:` URLs. The policy
   allows page-initiated `javascript:` either way.
7. **[verify] `WKNavigationType` and user gestures.** Script-simulated clicks may report
   `.linkActivated`. This only affects whether an external-app request is prompted or silently
   blocked; a prompt is always required.
8. **[verify] Entitlements wiring.** Tauri 2.12.5 has no config key for iOS entitlements. After
   `cargo tauri ios init`, the keys in `src-tauri/ios/Entitlements.plist` must be copied into
   `gen/apple/snorkle_iOS/snorkle_iOS.entitlements` (or provided via a custom XcodeGen template,
   `bundle.iOS.template`). Also verify that `NSFileProtectionComplete` covers the Application
   Support directory Tauri resolves for `app_data_dir`.
9. **[verify] Private-mode wipe.** One non-persistent `WKWebsiteDataStore` per private session
   (shared by private tabs) is wiped with `removeDataOfTypes:` and released when the last private
   tab closes. I could not verify that WebKit retains nothing else, such as HSTS state, the memory
   cache in the network process, or the back/forward cache. **[decide]** Safari-style one store per
   private *tab* would be stricter but breaks logins across private tabs.
10. **[verify] Upgrade-related WebKit APIs.** `upgradeKnownHostsToHTTPS`,
    `inactiveSchedulingPolicy`, `elementFullscreenEnabled` and `setInspectable` are guarded with
    `respondsToSelector:`. Their exact iOS availability was not confirmed.
11. **[verify] ATS in web content.** I set `NSAllowsArbitraryLoadsInWebContent` so HTTP can load
    after explicit consent, on the assumption that ATS would otherwise block it inside WKWebView.
    Not confirmed for iOS 26/27, and App Review may ask for a justification.

## Security design

12. **[decide] IDN policy.** It is UTS #39 "highly restrictive" plus hand-curated
    Cyrillic/Greek/Armenian lookalike sets and a forbidden-character list. It has not been tested
    against Chromium's IDN spoof corpus, and it does not catch pure-ASCII lookalikes (`rn`/`m`,
    `paypa1`). Options: port Chromium's skeleton-vs-top-domains check, or keep the stricter
    punycode fallback.
13. **[verify] PSL freshness.** The Public Suffix List is compiled in (`psl =2.1.245`). New
    private suffixes added after that release are misread as registrable domains until a
    dependency bump. **[decide]** Choose an update cadence.
14. **[verify] Popups with `window.opener`** (decided 2026-10-30, to fix Google sign-in on
    Pinterest): popups are real web views built from WebKit's configuration and appear as a new
    tab; `window.close()` returns to the opener, and the opener is protected from discard while
    its popup is in front. To check on device: the Google → Pinterest flow completes; WebKit
    applies `noopener` to `target=_blank` links; popups get the opener's rule lists and user
    scripts (they share its content controller).
    2026-10-30: sized popups are shown as a sheet over the still-visible opener, because a hidden
    opener is suspended (`inactiveSchedulingPolicy`) and cannot receive the sign-in result. The
    bundled filter lists were checked against Google sign-in URLs (script, button iframe, popup,
    sign-in page) on pinterest.com: no blocking or hiding rule matches. Still unverified: whether
    WebKit calls `createWebView` at all for Pinterest's button (its popup blocker drops
    `window.open` calls it does not count as user-initiated, without telling the app), and
    whether `window.opener` survives (a 2024 Apple forum report says it is null in WKWebView
    popups from iOS 17.5 on). Use the in-app console to see which step fails.
15. **JavaScript dialogs** (`alert`/`confirm`/`prompt`): supported since 2026-11-30, drawn by the
    chrome rather than a native `UIAlertController` / `NSAlert` (ARCHITECTURE §5n, channel C26).
    Before, they were suppressed with a note naming the origin. See "Dialogs, fullscreen, media and
    the Substack pin (2026-11-30)" below for what is left to check.
16. **[decide] Safe Browsing.** `fraudulentWebsiteWarningEnabled = true` (WebKit's default). Apple
    proxies the lookups to a Safe Browsing provider. You asked for no telemetry by default. Is this
    acceptable as a security feature, or should it be off or opt-in?
17. **[decide] Camera/microphone usage strings** are in `Info.ios.plist` so `getUserMedia` can
    prompt. Remove them if you prefer no capture support.
18. **[decide] Link previews are disabled** to prevent unpoliced preview loads. **Element
    fullscreen** was disabled for the same reason (fullscreen phishing) until 2026-11-30, when the
    owner asked for sites' video players' fullscreen to work: it is on (`CONTENT_VIEW_SPEC`,
    ARCHITECTURE §5n). **[verify]** What WebKit shows a person in element fullscreen in a third-party
    app: on iPadOS, its own exit control, and whether it still warns when typing starts in
    fullscreen (Safari's protection against a fake keyboard or address bar); on macOS, how to leave
    besides Escape. If neither platform shows the site's address, a page can show a convincing fake
    browser there; an option is a Settings switch (off: no Fullscreen API).
19. **[verify] User agent.** Resolved 2026-10-29 at your request after Gmail reported "This
    browser is not supported": content views now send Safari's iPad desktop UA
    (`CONTENT_VIEW_SPEC.safari_desktop_user_agent`, version taken from the running OS) and request
    desktop content mode. Sites cannot tell Snorkle from Safari. To verify on device: Gmail and
    Google sign-in work; `navigator.userAgent` in the page inspector matches Safari's; and in narrow
    Split View, Safari would switch to mobile layout but Snorkle stays desktop (known difference).
20. **[verify] Tauri's local-origin rule.** Tauri treats `https://tauri.localhost` as local. This
    does not affect content views (they are not Tauri webviews), and policy blocks those hosts
    anyway. It matters only if a remote page were ever loaded into the chrome webview, which no
    code path does.
21. **Downloads** (supported since 2026-11-03, ARCHITECTURE §5h, channel D1; see 95–100).

## Product and functionality gaps

22. **[decide] Default search engine** is DuckDuckGo; no search suggestions, since suggestions
    would send keystrokes off-device.
23. **[verify] Content blocking** (decided 2026-10-29: Brave's adblock-rust converter, EasyList +
    EasyPrivacy bundled, per-site allow toggle, no scriptlets). Still to check on a device:
    (a) how long WebKit takes to compile the 127k rules / 3 lists on first launch, and the
    memory it uses (after that the compiled lists are reused via the cache key);
    (b) that `WKContentRuleListStore` completion handlers run on the main thread (asserted;
    a violation aborts);
    (c) that `if-top-url` with `ignore-previous-rules` disables blocking for subdomains of an
    allowed site, as the regex intends;
    (d) page-load cost of about 2,000 generic `css-display-none` rules;
    (e) how many sites break. The converter drops rules WebKit can't express (scriptlets, some
    `$` options), so blocking is weaker than uBlock Origin. YouTube-style video ads are not
    blocked.
    **[decide]** Lists refresh only with app updates (`scripts/update-filter-lists.sh`). They
    expire in about 4 days upstream, so ship regularly or add an opt-in updater (an app-initiated
    network request, which needs a review).
24. **[decide] Development team** is a placeholder. (Bundle identifier decided 2026-11-17:
    `com.laffan.snorkle`, replacing the placeholder `com.example.snorkle`.)
25. **[gap] Multiple windows / Stage Manager scenes.** Only one scene is supported; Tauri's
    `SceneRequested` is not handled.
26. **[gap] Background media.** A tab playing audio can be discarded by the budget. WKWebView's
    `mediaPlaybackState` (iOS 15+) could exempt it. Since 2026-11-30 leaving a tab pauses its media
    (ARCHITECTURE §5n), so only media started again in a tab not shown keeps playing there.
27. **[gap] Storage.** JSON files are capped at 5,000 history entries. Move to SQLite if history
    search becomes a feature. `interactionState` is kept in memory only, so discarded tabs lose
    back/forward history across app restarts.
28. **[gap]** Accessibility audit, hardware-keyboard shortcuts, find-in-page, reader mode, printing.
29. **[gap] Desktop dev build** renders the chrome only; no web content off iOS (non-goal).
30. **[verify] IPC test scope.** `ipc_isolation.rs` exercises Tauri's ACL on MockRuntime, not the
    iOS IPC transport. The on-device probe (`tests/device/ipc-probe.html`) covers the content views.
    Run it on hardware before each release.
31. **[decide] Per-site ad-blocking exceptions in private tabs** are disabled, because the
    setting is persisted. A memory-only exception would need separate rule lists for the private
    profile.
32. **[verify] Sidebar on device.** Docked at ≥ 700 pt window width; below that it slides over
    the page (pages are hidden while it is open). The 700 pt threshold, safe-area handling in
    Stage Manager, and the moment the native page view moves (instantly, while the sidebar
    animates) need checking on hardware.
33. **[decide] User scripts run in an isolated world.** Pages can't see or interfere with them,
    but scripts can't read page JavaScript variables either (only the DOM). Many Greasemonkey
    scripts expect page access (`unsafeWindow`). Running in the page world would be more
    compatible and more exposed; that change needs a review.
34. **[decide] User scripts also run in private tabs.** They persist nothing about browsing, but
    a script could itself send data somewhere. Currently they apply in private tabs.
35. **[verify] User scripts on device.** Check: a `<style>` added at document start in the
    client world applies before first paint; `removeAllUserScripts` + re-adding takes effect on
    the next load; scripts do not run in iframes.
36. **[verify] Black-and-white mode.** `html{filter:grayscale(1)}` should not break fixed
    positioning (the CSS spec exempts the root element) and should cost little GPU on long
    pages. Video and canvas get the filter too. Pages can remove the style element (cosmetic
    only). It is now on by default (2026-10-30) and colour is a session-only toggle: check that
    the first page after launch never paints in colour.
    **Hidden images** (2026-10-30) use a second constant style at document start. To check: no
    image flashes before the style applies; iframes (main-frame-only scripts) still show their
    images; `<img>` files are still downloaded (only CSS background images are skipped).
    **[decide]** Block image loads too, with a WebKit content rule (`resource-type: image`,
    saves data, needs a reload to toggle). (2026-11-02: what each launch starts with is now a
    setting, Settings → General; see 64.)
37. **[verify] Split view.** Tap-to-focus uses a gesture recognizer that fires simultaneously with
    WebKit's own and does not cancel touches. Confirm links and scrolling are unaffected. The
    50/50 split has no draggable divider yet. The memory budget counts both panes as protected;
    split is refused when the budget is below 2 live views. Several pairs can exist (2026-10-30);
    only the one on screen is protected. **[gap]** Pairs are not saved in the session, and
    private and normal tabs cannot be paired (the sidebar lists them separately).
38. **[verify] Sidebar resizing** reports the new content inset once per animation frame, so the
    page re-lays out continuously while dragging. Check smoothness on heavy pages; if it is
    choppy, move the content view only on release and show a placeholder edge while dragging.
39. **[verify] Drag and drop on touch.** Uses long-press (280 ms) then pointer events, with
    `touchmove.preventDefault()` once dragging. Verify there is no conflict with iPadOS
    long-press menus or text selection in the chrome webview. Private tabs cannot be dropped
    into bookmarks. Tabs themselves cannot be reordered yet. Dragging a tab out of a split pair
    onto the page area relies on the chrome webview still receiving the pointer while it is
    over a native content view (touch sequences stay with the view they began in); verify.
    Tab close buttons show on hover (`any-hover: hover`) and on the active tab otherwise; check
    a first tap on a tab still opens it on iPadOS with a trackpad attached.
40. **[decide] Website data** (Settings, 2026-10-30): separate Delete buttons for cache, cookies,
    site data, and "logins" (cookies + site data, i.e. signed out everywhere), for the default and
    current private stores. Passwords are not the app's to delete (iOS Passwords app); HTTP
    authentication credentials WebKit may keep are not cleared. Open pages keep what they have in
    memory until reloaded.
41. **[verify] Keyboard shortcuts.** ⌘T/⌘S/⌘1–5 use `UIKeyCommand`s on content containers with
    `wantsPriorityOverSystemBehavior`, so they take precedence over page shortcuts (e.g. ⌘S in web
    editors). Check that UIKit offers them while a page has focus, and that the chrome's own
    handler fires when the address bar or sidebar has focus.
    ⌘W (2026-11-01) closes the current tab: a content key command while a page has focus, and
    otherwise the main menu's Close command, which the app replaces with "Close Tab ⌘W" by adding
    `buildMenuWithBuilder:` / `snorkleCloseTab:` to Tauri's app-delegate class at runtime
    (`ios/menu.rs`). Check on device that the class did not already define them (else the menu
    keeps "Close Window") and that the menu bar shows "Close Tab".
42. **[verify] Favicon snapshots.** Check: an off-screen web view inside the window renders, so
    `takeSnapshot` returns pixels; the "blank icon" heuristic (PNG < 220 bytes) suits real sites;
    sites without `/favicon.ico` (icon only in `<link rel=icon>`) fall back to letter tiles.
    Fetching `<link rel=icon>` would need JS or HTML parsing in the hidden view, so it is not done.
    2026-10-30: icons showed as broken images on device. The cause was not identified (no device
    here); the snapshot is now redrawn into a standard-range 8-bit sRGB bitmap before PNG encoding,
    storage accepts only 8-bit RGB/RGBA PNGs up to 512 px, the old icon cache is deleted, and the
    chrome falls back to the letter tile if an image still fails. The console logs each fetch
    ("favicon <host>: 128×128, depth 8, …") and any display failure.
43. **[decide] ⌘1–5 order** is pins, bookmarks, then tabs. Since 2026-10-30 each pin and bookmark
    owns one tab (not listed with the other tabs) that opening it returns to, wherever that tab
    has navigated since. **[gap]** There is no way to close a pin's tab without unpinning.
44. **[verify] Console capture on device.** Check: the page-world hook is installed before page
    scripts run (document start) in iframes too, e.g. Google's sign-in button frame; removing
    the handler and scripts when Record is turned off takes effect on the next load;
    `WKScriptMessage.webView` matches the mounted web view (used to attribute messages to tabs;
    popups share their opener's content controller); the clipboard copy works in the chrome
    webview. **[decide]** Release builds record nothing until the user turns Record on; pages can
    detect the hook while it is on.
45. **[verify] View modes per tab and headers view.** (The headers view was removed 2026-11-16; the popup and controller points still apply to view modes.) Check: a popup shares its opener's content
    controller, so installing per-tab scripts for one rewrites the other's (exemptions are copied
    to popups to keep them consistent); the client-world handler is not visible to page scripts
    (`window.webkit.messageHandlers.snorkleHeadings` undefined in the page world); the extractor
    keeps up on single-page apps; heading indices can shift between report and click on pages
    that change quickly.
46. **[verify] AI connections on device.** Check: Keychain add/read/delete work under the app's
    entitlements and `kSecAttrAccessibleWhenUnlockedThisDeviceOnly`; `NSURLSession`'s completion
    runs off the main thread as assumed; the OpenAI model filter (`snorkle_core::ai::is_text_model`)
    still matches the account's chat models; the Responses API reply shape (`output[].content[]`
    `output_text`). Anthropic requests send `anthropic-version: 2026-10-21` and, for Claude Fable
    5.1 / Opus 5.5 / Opus 5 / Sonnet 5.5, the server-side refusal fallback (`fallbacks: "default"`,
    beta `server-side-fallback-2026-07-01`). **[decide]** Keys are device-only (no iCloud
    Keychain sync); the domain, script and prompt are sent to the provider under the user's own
    account terms.
47. **[superseded 2026-11-16: the summary view replaced Detect Headers]** **Detect Headers.** The sample is collected in the client world (computed styles of
    up to 8,000 elements, once per press); check the cost on very large pages. Rules are keyed by
    registrable domain and apply to its subdomains; a site whose layouts differ by section may
    need re-detecting. **[decide]** Pressing the button sends up to 200 short text snippets from
    the page to the AI provider.
48. **[verify] Floating URL pill** (2026-11-01). Pages now run the full window height and the pill,
    its ⋯ popup and toasts are cut out of them (layer mask + `pointInside:withEvent:` on the
    containers, `ios/keys.rs`). Check on device: the pill, popup and toasts are tappable and the
    page receives taps right next to them; scrolling a page under the pill feels normal (WebKit
    does not know about the hole, so the page's last lines sit under the pill unless scrolled);
    the mask follows the sidebar while it is dragged; text selection handles and the keyboard
    accessory near the bottom edge. With a pointer, the pill is translucent until hovered, so the
    chrome's background (not the page) shows through it. **[decide]** Whether pages should get a
    bottom inset (`scrollView.contentInset`) so their end can scroll clear of the pill.
49. **[verify] ⌘-click** relies on `WKNavigationAction.modifierFlags` (iOS 18.4+, `UIKeyModifierFlags`),
    read with `msg_send` after `respondsToSelector:`. Check that WebKit sets it for trackpad and
    mouse clicks with ⌘ held, that links with `target=_blank` arrive with no target frame as
    assumed, and whether a hidden background view loads before it is shown
    (`inactiveSchedulingPolicy = .suspend` may defer it until the tab is opened). New background
    tabs are inserted right after the current tab, so several open in reverse order. ⌘-click on
    pins, bookmarks and history entries in the chrome is not handled.
50. **[verify] Content not reflowing after a panel closes.** Reported on device: with the headers
    view turned off the page kept its narrower width. The chrome reports the new inset correctly
    (checked in a desktop browser with a mocked bridge), so the cause is assumed to be WebKit
    keeping the zoom scale it used while the area was narrower (desktop content mode). The host
    now sets the web view's frame explicitly and, 0.35 s after the area widens, zooms any page
    whose content is narrower than the view to fill it. Unverified on device; if it persists,
    log `scrollView.zoomScale`, `minimumZoomScale` and `contentSize` before and after.
51. **[decide] Page chat** (2026-11-01) sends the page's visible text (≤ 48,000 chars), title, URL and
    selection to the chosen provider with every message, also in private tabs and on any site
    (including signed-in pages such as mail). The panel says so; nothing is sent until the user
    sends a message. Pages can attempt prompt injection through their text; the model is told the
    page is data, and replies are only displayed, but a reply could still be misleading.
    Anthropic prompt caching is not used, so long pages cost their full input price each turn,
    and the estimate equals list price × reported tokens.
52. **[verify] Hide media on hover** (2026-11-01). The fade animates `filter` between
    `grayscale(1) contrast(0) brightness(1.57)` and `grayscale(1) contrast(1) brightness(1)` with
    `transition: … !important`, which overrides the page's own transitions on media elements.
    The pointer tracker uses `pointermove` (not touch) and `elementsFromPoint`; check its cost on
    image-heavy pages and that iPad trackpad hover produces pointer events in WKWebView.
53. **[superseded 2026-11-16]** **Detect Headers sections.** The prompt asks for section labels at level 1 and
    stories at 2–3; the panel groups whenever there are at least two top-level entries with
    deeper ones under them, which also applies to ordinary pages with several h1s. Rules stored
    before this change keep their old levels until Detect Headers is pressed again.
54. **[verify] Shortcuts in the main menu** (2026-11-01). All shortcuts are now menu key commands
    (`ios/menu.rs`), added to tao's app-delegate class at runtime like ⌘W before, to fix ⌘T doing
    nothing with the sidebar hidden (assumed cause: no first responder, so neither the chrome's
    JavaScript nor the content containers saw the key). Check: the menu bar shows File → New Tab /
    Add Bookmark / Close Tab, View → sidebar items, Edit → Find on Page (the system Find menu is
    replaced) and a Tabs menu; ⌘⇧\ matches with input `\` plus Shift on US and other layouts;
    the chrome's keydown and the menu do not both act (de-duplicated within 60 ms); system
    shortcuts are not shadowed. **[decide]** "Shift+D" was implemented as ⌘⇧D, since a bare Shift+D
    would fire while typing a capital D.
    2026-11-01: crashed on launch on iPad. Probable cause (not confirmed with a crash log): two
    menu commands (⌘S and ⌘\) with the same action and property list, which UIKit rejects with an
    exception while building the menu. Property lists are now unique per entry (tested), each
    target menu is looked up before it is edited, and the build runs inside
    `objc2::exception::catch`: on an exception the menu bar keeps the system's menus, the shortcuts
    fall back to the content containers' key commands, and `[snorkle] menu: …` is logged.
55. **[verify] Find in page** (rewritten 2026-11-02: highlights instead of WebKit's selecting
    `findString:`). Assumed: `CSS.highlights` set from the isolated client world paints in the
    page (WebKit keeps one highlight registry per document; the JS map is per world); Highlight
    API needs Safari 17.2+, so iPadOS 26 has it. Without it the script still counts and scrolls,
    but nothing is highlighted. Limits: a match split across elements (`<b>`, links) is not
    found; text in closed shadow roots and iframes is not searched; matches are found again
    when the page replaced their text, otherwise kept, so text added after the search is missed
    until the query changes. The highlight colour is fixed (orange-yellow; light gray in black
    and white).
56. **[verify] Sidebar pop-over.** Closing it when the pointer leaves relies on the chrome's web
    view getting `pointerleave`/`mouseout` when the pointer moves from a hole onto a page view.
    If it does not, the pop-over stays until a tap outside or Escape.
57. **[verify] Round 4 (2026-11-01).**
    (a) `focus_chrome` (`becomeFirstResponder` on Tauri's WKWebView) followed by `input.focus()`
    gives the palette keyboard focus after ⌘T from a page; WebKit may still ignore programmatic
    focus without a user gesture.
    (b) The share sheet and dictionary are presented from the window's root view controller as
    popovers anchored to the root view; check they appear over the page views and dismiss cleanly.
    (c) Selection menu placement assumes the page's visual viewport width maps onto the pane width
    (`k = pane width / vw`); check at zoomed-in and desktop-scaled pages, in split view, and that it
    does not fight the system's own selection callout on touch.
    (d) ⌘I now toggles images and takes priority over pages (italic in web editors); ⌘D likewise.
    (e) Rebinding rebuilds the menu bar; check that UIKit picks up `setNeedsRebuild` promptly and
    that punctuation keys other than `\` match on non-US layouts.
    **[decide]** "Google This" always uses Google (the address bar's default is DuckDuckGo).
    Settings → AI now has Authentication and Uses (Site script helper, Ask Selection, Header View
    Parsing; since 2026-11-16 Summary View in its place), each with its own service and model; earlier per-provider model choices are used
    as the defaults.
58. **[verify] Round 5 (2026-11-01).**
    (a) Animated sidebar: content frames animate with `UIView.animateWithDuration(0.25)` while the
    CSS slide runs; the layer mask is set for the final frame, so a narrowing page may clip early
    during the animation, and WKWebView may relayout once at the end rather than continuously. The
    URL pill moves without animation.
    (b) Dark mode: the detector runs at document end, on load and after 1.5 s, so a light page may
    flash light before it is inverted; pages that change theme later are not re-checked. CSS
    background images are inverted with the page (only `img`, `picture`, `video`, `canvas`,
    embeds and `iframe` are inverted back). `:has()` (Safari 15.4+) is used to combine with the
    other modes. Check that `overrideUserInterfaceStyle` on WKWebView switches
    `prefers-color-scheme` for already-loaded pages.
    (c) **[decide]** The chat archive keeps up to 60 chats with up to 48,000 characters of page
    text each, in the app container (data protection as for other files), until deleted; there is
    no "delete all" yet. Private-tab chats are never stored.
59. **[verify] Sidebar and shortcuts (2026-11-02).** Reported on device: shortcuts stopped working;
    the sidebar snapped open from the pop-over; pinning the pop-over replayed the opening. The
    snap was a CSS rule (half opacity with a pointer) replacing the sidebar's `transition`, so
    only opacity animated; one transition list now covers slide, reshape and opacity. Pinning
    replayed because moving from the pop-over onto its toggle tab (outside the sidebar) counted
    as leaving; the tab and sidebar are now one hover region, and the pop-over opens only after
    160 ms on the tab. The shortcut failure was not reproduced (the chrome's handling works in a
    desktop browser; the native path did not change); the in-app console now logs whether the
    menu-bar shortcuts were installed (`menu: …`) and each shortcut the native side receives
    (`shortcut …`), to find out on device. Also reported: with the chat open, hovering the
    toggle "flies out an entire new tab"; not reproduced, assumed to be the pop-over opening
    on a passing pointer.
60. **[verify] Sidebar rewrite (2026-11-02).** Attached and flyout modes as specified by the owner
    (⌘\ rules: attached hidden → show; attached shown → hide; flyout hidden or shown → attached,
    shown). The page cut-outs now glide with the slide; this relies on Core Animation
    interpolating the mask path, which only works while the holes keep their shape (count and
    corners). A toast or popup appearing mid-slide changes the set and the mask jumps to the end
    state. If the URL pill would overlap the flyout (narrow but not "narrow" windows), the two
    holes merge into one rectangle. Hover-to-show depends on the chrome receiving pointer events
    at the window edge (see 56).
61. **[verify] Dark mode load dim.** The page stays at 20% brightness from document start until the
    detector runs at document end; pages that take long to reach DOMContentLoaded stay dim that
    long. Media are dimmed until hovered; media under overlays (video players) are not undimmed by
    pointing unless hide media's pointer tracker is running.
62. **[verify] Shortcuts moved to the app delegate (2026-11-02).** Reported: ⌘\, ⌘⇧\ and ⌘T dead
    since the shortcut editor (round 4), and recording stuck at "Press keys…". Round 4 made the
    menu bar rebuild with the shortcuts at launch and added ⌘I, which the system's Format menu
    also uses; the exact failure was not observed (no device here). Shortcuts are now responder
    key commands of the app delegate, and recording uses native key commands. Check: every
    shortcut works with a page, the chrome, or nothing focused; recording finishes; the
    console shows `keys: shortcuts offered by the app delegate`. Whether responder key
    commands win over a menu-bar item with the same keys (⌘I and Italic in text fields) is
    unverified. ⌘S was removed (⌘\ remains).
63. **[verify] View-mode exemptions are saved with the session** (`SessionTab.exempt`), restored
    before the restored views are created; not for private tabs.
64. **[verify] Round 7 (2026-11-02).**
    (a) **Launch view modes.** Settings → General sets what black and white, hide media and dark
    start as at every launch (`view-modes.json`); changing one there also applies it now. The
    moon button stores dark too (owner request: dark persists); the palette and images buttons
    stay session-only. The Keyboard and ad-blocking explainer rows were removed; the EasyList /
    EasyPrivacy credit is kept as a line under General, since CC BY-SA 3.0 requires attribution.
    (b) **Pins ignoring single clicks** (reported: frequent, worse with nytimes.com and Google
    Drive, a double click works, later a single click works again). Cause found in the chrome:
    with a mouse or trackpad, a press started a drag after 120 ms even without movement, and
    every ended drag swallowed the click. A click held a little longer did nothing; reproduced in
    a desktop browser (a 400 ms press on a pin did not open it). The busy-page link is assumed,
    not observed: while the app's main thread is busy with a heavy page, the pointerup reaches
    the chrome late, so short presses also crossed 120 ms. Now mouse drags start only after
    the pointer moves 8 px, and a drag that never moved lets its click through (touch keeps the
    280 ms long-press). Tabs and bookmarks used the same code and get the same fix. Check on
    device with the trackpad while a heavy page loads.
    (c) **"Disable for this tab" for hide media lost after relaunch** (reported). Not reproduced:
    exemptions are saved with the session since round 6 (63), and the core test round-trips
    them. If the report predates that build, it is fixed there. Two weaknesses were fixed: the
    session write waited for 400 ms without any storage job, so a steady stream of navigations
    and history entries could postpone it indefinitely (it is now written at most 400 ms after
    the first change); and a pending write is flushed when the app enters the background. The
    in-app console logs at launch `session: N tabs restored; view modes …; off per tab: …`,
    which shows whether the exemption came back.
65. **[verify] Dark mode: videos shown inverted** (reported on the nytimes.com homepage,
    2026-11-02). Not reproduced (no device; nytimes.com is unreachable from this environment).
    Working assumption: WebKit does not reliably apply a filter on the `<video>` element itself to
    a playing video (its picture is a separate compositing layer, hosted from the GPU process),
    while the root's `invert` still reaches it. The counter-filter now goes on the video's frame
    (the nearest same-size ancestor, `data-snorkle-media-box`) and media inside it get none, which
    is right whichever of the two filters WebKit drops. Other possible causes this also covers:
    a video inside an open shadow root (the style cannot match it, but its host can be the
    frame). Not covered: a video with no same-size ancestor (letterboxed in a larger box; it
    keeps the filter on itself), videos in closed or nested shadow roots, CSS background images
    (inverted when hide media is off), WebGL canvases. Check on the device: NYT homepage loops
    playing, paused and hovered; a YouTube embed; a page with a letterboxed video. In Safari's
    Web Inspector, the frame element should carry `data-snorkle-media-box`. Cost: the detector
    rescans videos (and every element for open shadow roots) at most every 0.5 s while the page
    changes.
66. **[verify] Hide media and loading** (2026-11-02). Hidden `img` and `video` are forced to
    `opacity: 1`, so lazy-loading placeholders at opacity 0 show a gray box. Risk: an image kept
    at opacity 0 on purpose (crossfade carousels, hover-swap product images) now shows as a gray
    box over or under its neighbour while hidden; revealed media keep the page's opacity. An
    image pointed at before it has loaded pulses (registered custom property `--snorkle-pulse`
    animated under the `!important` filter; checked in Chromium, not in WebKit) and a
    `loading="lazy"` one is switched to `eager`. Lazy loaders that keep the real URL in
    `data-src` until the image scrolls into view are not triggered by pointing; containers kept
    at opacity 0 still hide their images.
67. **[verify] Page scale** (2026-11-02; reworked 2026-11-03). Reported: `pageZoom` scaled text
    rather than giving the page more room. Now the web view is laid out at pane size / scale and
    drawn with a scale transform (bounds, center and transform; autoresizing only at 100%).
    Check: at 80% a site that served a large layout to the narrow window gets its wider one;
    taps, text selection (the menu uses pane width / `innerWidth`, so it should line up), find,
    pull to refresh and the fit-width check after a resize all behave; text stays sharp enough
    (WebKit draws at the view's own scale, then the compositor scales it). Popups open at 100%.
    No keyboard shortcuts yet. Sites that size their content to the window cancel the effect by
    design: Google Docs at its "Fit" zoom makes the page as wide as the window, so a wider
    viewport just gets a larger page (reported 2026-11-03); a fixed Docs zoom (e.g. 100%) avoids
    it.
68. **[verify] Google Calendar and Drive freezing** (reported 2026-11-03, with ad blocking off).
    Not reproduced (no device). Most likely cause found: the in-app console's page hook (on by
    default in debug builds) ran `JSON.stringify` on every argument of every `console.*` call
    before truncating, and posted every call to native, so an app logging large objects or
    logging in a loop stalled its own main thread. The hook now uses a bounded formatter and
    stops after 100 messages per 10 s per frame. Check first: does the freeze still happen with
    Console → Record off? If it does, the hook was not the cause; next suspects are the dark
    mode detector (video scan; the full shadow-root search now runs only at load) and hide
    media's pointer tracker.
69. **[verify] ⌘T after returning from another app** (reported 2026-11-03). Assumed cause: iPadOS
    left no first responder, so key commands were not delivered until a tap. On
    `UIApplicationDidBecomeActiveNotification` the host finds the first responder (public API:
    an action sent to nil, recorded by a method added to `UIResponder`) and, if there is none,
    makes the chrome's web view first responder; the console logs which (`keys: app active
    again …`). The chrome also refocuses an open palette or find bar on `visibilitychange`, and
    asks for focus once more if the first request came too early. If ⌘T still fails, the log
    line says whether a responder existed.
70. **[verify] Offline copies** (2026-11-03). Assumed: `loadData:` with the
    `application/x-webarchive` MIME type and the page's URL as base URL shows the archive, its
    navigation action carries that base URL (the core allows it as its own load), and
    `webView:decidePolicyForNavigationAction:preferences:decisionHandler:` (now implemented; WebKit
    calls it instead of the variant without preferences) can turn JavaScript off for it. The
    archive is WebKit's serialisation of the live page, so script-built content should be in
    it; pages that need scripts to show anything stay blank. Not covered: bookmarks never opened
    since this change (a copy is made on visit), private tabs, and copies of pages behind a
    sign-in are only as fresh as the last visit.
71. **[verify] Image menu** (2026-11-03). Trackpad right-click and two-finger click should fire
    `contextmenu` in WKWebView; long press uses touch events (0.5 s, under 10 pt of movement), and
    `-webkit-touch-callout: none` on images removes iOS's own callout (so a linked image's link
    callout is gone too). Images behind a sign-in fail (no cookies), and plain-http images fail
    under ATS. "Save Image" in the share sheet needs `NSPhotoLibraryAddUsageDescription` (added).
72. **[verify] Appearance** (2026-11-03). The window's interface style also reaches content views
    that have no override, so pages see `prefers-color-scheme` follow the app's setting (dark
    pages mode still forces dark on its views).
73. **[verify] Edge tab near the pointer** (2026-11-03). A `UIHoverGestureRecognizer` on the
    window's root view (recognising alongside every other recognizer) reports the pointer within
    160 pt of the left edge, at most every 33 ms. Assumed: it receives hover over page views and
    the chrome alike and does not disturb WebKit's own hover (`:hover`, menus on pages). The tab
    is hidden only with `(any-hover: hover)`; with a trackpad attached but used by touch, the
    hidden sidebar is reached with ⌘\ or by pointing.
74. **[verify] Split top and bottom** (2026-11-03). ⌘D / ⌘⇧D split with an empty tab, or change
    an existing split's layout. Check the panes, the start surface over the empty half, the
    selection and image menus' placement (pane geometry in `paneBox`) and dragging out of a pair
    in rows, and dragging the divider (8 pt gap, one update per frame; each update re-places
    the visible pages natively). Bookmark Page moved to ⌥⌘D; a saved custom binding that used ⌘D or ⌘⇧D now clashes,
    and Settings → Keyboard then refuses the set until one is changed.
75. **[decide] Opening a pin or bookmark** (2026-11-03) now returns to its tab as left; Return to
    Original URL in its menu goes back to the saved address. Before, every click went back to it
    (and reloaded sites that redirect, e.g. nytimes.com → www.nytimes.com).

## macOS (2026-11-03)

The macOS host (`crates/snorkle-content/src/macos/`, ARCHITECTURE §1a) type-checks and
clippy-lints for `aarch64-apple-darwin` against the objc2 AppKit/WebKit bindings
(`scripts/check-macos.sh`, stub C compiler, no SDK). **It has not been linked or run on a Mac.**
The WebKit side is the iPadOS code, now shared (`webkit/`), so items 6–7, 9–10, 14, 23, 35, 44–45,
55 and 70 apply on macOS too.

76. **[verify] First launch.** Assumed from wry 0.57.1 and tao 0.37.2 source: the window's content
    view is wry's `WryWebViewParent` holding the chrome's `WKWebView`; `WebviewWindow::ns_window`
    returns that window during `setup`; a view added to the content view afterwards is above the
    chrome (hit-tested first, drawn on top). If pages do not appear, or clicks on the sidebar do
    nothing, check these first.
77. **[verify] Masks and hit-testing.** All views in the hierarchy are unflipped, on the
    assumption that a layer-backed unflipped view's layer then uses the view's coordinates (no
    `geometryFlipped`), so the mask path is built bottom-up. If cut-outs appear mirrored
    vertically (the pill's hole at the top of the page), that assumption is wrong. Check: the
    pill, its ⋯ popup, toasts, the find bar and the sidebar's edge tab are drawn and clickable over
    a page, the page is clickable right next to them, and the cut-outs glide with the sidebar.
78. **[verify] Hover and cursor in holes.** Mouse moves are delivered by tracking areas, which
    know nothing of the holes, so a page under the pill may still see `:hover` and set the cursor
    while the pointer is over the pill. Clicks and scrolling are hit-tested and are correct.
79. **[verify] Shortcuts.** The key monitor consumes bound ⌘ combinations before the menu bar, so
    ⌘W closes a tab instead of Tauri's default "Close Window", and ⌘F/⌘G/⌘D/⌘I/⌘T go to the
    browser while a page has focus. Keys are read with `charactersByApplyingModifiers:` (no
    modifiers), so ⌘⇧\ reads as `\` plus Shift; check on a non-US layout. Held keys do not repeat
    a shortcut. **[decide]** No ⌘R (reload), ⌘L (address bar) or ⌘[ / ⌘] (back, forward) yet: the
    shortcut list is shared with the iPad.
80. **[verify] Title bar.** `titleBarStyle: Overlay` with `trafficLightPosition` (16, 20) is meant
    to centre the buttons in the sidebar's 40 pt strip; the exact offset depends on the macOS
    version's title-bar height and may need adjusting. The buttons are hidden whenever the chrome
    reports no docked sidebar (hidden, flyout, narrow window, full screen keeps its own). Check that
    the strip drags the window and a double-click zooms it (Tauri's drag script, permissions
    `core:window:allow-start-dragging` and `allow-internal-toggle-maximize`). **[decide]** With the
    sidebar hidden there is nowhere to drag the window.
81. **[verify] Engine version.** The gate and the user agent use `CFBundleShortVersionString` of
    `/Applications/Safari.app` (falling back to the OS version). Check that it reads e.g. `27.2` on
    macOS 15 and 26 with Safari 27 installed, and that Google sign-in accepts the UA.
    `os::MACOS_SAFARI_LATEST` (27.2, found 2026-11-03) must be updated with each Safari security
    release, like `LATEST_KNOWN_PATCH` (item 2; Safari 27.2's existence suggests iPadOS 27.2 is
    out too, which that table does not list yet).
82. **[verify] Page scale** on macOS is `WKWebView.pageZoom`, assumed to reflow in a wider viewport
    (as Safari's ⌘−) rather than scale the bitmap. Pinch zoom on the trackpad is turned on
    (`allowsMagnification`, off by default on macOS), as the iPad has it.
83. **[verify] Keychain.** Unsigned and ad-hoc-signed builds get `errSecMissingEntitlement` (-34018)
    from the data-protection keychain and fall back to the login keychain, where any app the user
    approves can read the key, and rebuilt binaries may trigger an access prompt. Signed builds
    with an application identifier should use the data-protection keychain; check which one is
    used (Keychain Access shows login-keychain items).
84. **[gap → done 2026-11-23] No memory pressure handling** on macOS (now: libdispatch's
    memory-pressure source, `macos/pressure.rs`, passes warning and critical on as a memory warning) (no memory-warning notification is observed;
    a `DispatchSource` memory-pressure source would be the equivalent). The live-view budget is by
    physical RAM as on the iPad.
85. **[gap] No pull to refresh** on macOS (no `UIRefreshControl`); back/forward swipes on the
    trackpad work (`allowsBackForwardNavigationGestures`).
86. **[verify] Session on quit.** `RunEvent::Exit` writes a pending session synchronously (up to
    2 s). Resigning active (switching apps) does what entering the background does on the iPad
    (idle views are discarded by the TTL tick, the session is written).
87. **[verify] Image menu and system UI.** Share uses `NSSharingServicePicker` anchored above the
    share button; Download asks for a location with a save-panel sheet; Copy writes an `NSImage` to
    the pasteboard; Define uses Look Up (`showDefinitionForAttributedString:atPoint:`) at the
    selection's bottom-left. Check placement in split view and with page scale.
88. **[verify] Favicons.** The hidden web view sits outside the root view's bounds (in the window)
    so WebKit renders it; its background is white (transparency needs a private API), so icons
    with transparency get a white backdrop. A white snapshot is assumed to encode below the
    220-byte "blank" threshold.
89. **[decide] Minimum macOS 15.0** (`bundle.macOS.minimumSystemVersion`); browsing additionally
    needs Safari 26 or later. The app is not sandboxed (the WebContent processes are, by WebKit).
    Data at rest relies on FileVault (no per-file data protection on macOS).
90. **[verify] Default browser.** Declaring the `http`/`https` URL schemes should list Snorkle under
    System Settings → Desktop & Dock → Default web browser; no document types are declared, so
    `.html` files do not open in Snorkle (file URLs are refused by the core anyway).


## Round 9 (2026-11-03, both platforms)

91. **[decide] Saved page text** is read from every page a non-private tab loads (1.5 s after the
    load finishes), including signed-in pages such as mail and banking, and kept on disk for the
    100 most recently visited pages until they leave history. It is the same data the page chat
    reads (C17), but without a user action each time. Options if this is too broad: skip pages
    with password fields, skip sites the user lists, or keep text in memory only.
92. **[verify] Saved text quality.** `innerText` 1.5 s after load: single-page apps that render
    later, infinite scrolls and pages behind overlays may save little or the wrong text. Each
    visit replaces the page's previous text. Text over 48,000 characters is cut.
93. **[verify] ⌘⇧T** opens the page in a new tab at the end of the list (not where the tab was),
    without its back/forward history; closing a tab and then removing its page from history makes
    ⌘⇧T skip it. The closed list is lost when the app quits.
94. **[verify] History selection.** Shift-click on a row extends from the last row clicked in
    Select mode; on iPad, Shift needs a hardware keyboard (each tap otherwise toggles one row). The
    × replaces the time on hover and is always shown on touch-only devices.


## Downloads (2026-11-03)

95. **[verify] Download triggers.** (2026-11-04: downloads from a frame inside the page now
    wait for the user's Allow / Block in a prompt above the URL bar; WebKit's decision handler is
    held, and unanswered requests are blocked after 60 s.) Assumed: WebKit asks `decidePolicyForNavigationResponse` for
    attachment and non-renderable main-frame responses, honours `.download`, then calls
    `webView:navigationResponse:didBecomeDownload:`; links with `download` arrive with
    `shouldPerformDownload` and `.linkActivated`. Blob and data downloads made by script
    (`a.click()` on a generated link) depend on WebKit reporting them that way. Downloads from
    subframes (some sites use a hidden iframe) ask the user (decided 2026-11-04).
96. **[verify] Progress.** `WKDownload.progress` is assumed to count bytes
    (`completedUnitCount`/`totalUnitCount`); servers without a length show an indeterminate bar.
97. **Limits** (decided 2026-11-04). At most 5 downloads per tab per minute, 20 at once, and
    500 MB for all downloaded files together (`storage::MAX_DOWNLOADS_TOTAL_BYTES`): new downloads
    are refused, one announcing a size that does not fit is refused, and a running one is stopped
    when the total passes the cap. `downloads/` is excluded from device backups
    (`NSURLIsExcludedFromBackupKey`; iCloud/Finder backups on iPadOS, Time Machine on macOS;
    **[verify]** that Time Machine honours it).
98. **[verify] Export.** iPadOS: the Files export picker copies the file (the staged copy stays
    until deleted). macOS: a save-panel sheet, then `NSFileManager` copy (keeps the quarantine mark;
    an existing file at the destination is replaced after the panel's own confirmation).
99. **[verify] Popups.** A `target=_blank` download link opens a new tab that stays empty while the
    file downloads; Safari closes such a tab. Resuming failed downloads is not supported (WebKit's
    resume data is discarded); a download interrupted by quitting is deleted at the next launch.
100. **Private downloads** (confirmed 2026-11-04) are listed for the session and deleted (with
    their files) when the last private tab closes, unless saved or shared before.

101. **[blocked] Passkeys** (reported 2026-11-04 on macOS: Google sign-in fails with
     `passkey_first_auth_factor_error`). Cause: WebKit accepts WebAuthn requests from a third-party
     browser only for relying parties tied to the app's App ID, unless the app has Apple's managed
     entitlement `com.apple.developer.web-browser.public-key-credential` (macOS 13.3+, Mac Catalyst;
     request form "macOS Browsers Passkeys", Account Holder only). Not fixable in code. To verify
     once granted: whether WebKit asks for the person's consent itself or the app must call
     `ASAuthorizationWebBrowserPublicKeyCredentialManager.requestAuthorizationForPublicKeyCredentials`
     (AuthenticationServices; not linked yet); and, on iPadOS, whether
     `com.apple.developer.web-browser` enables passkeys in `WKWebView` (assumed, unverified).


## Round 10 (2026-11-04)

102. **[blocked] Default browser on iPadOS** (reported 2026-11-04: Snorkle is not listed under
     Settings → Apps → Default Apps → Browser App). The list includes only apps signed with
     `com.apple.developer.web-browser`, which Apple grants per bundle identifier. Found: the
     bundle identifier is still the placeholder `com.example.snorkle`, and the entitlement reached
     the signed app only if someone copied it by hand into the generated Xcode project after every
     `tauri ios init` (Tauri 2.12 merges `Info.ios.plist` but never entitlements;
     `tauri-cli` 2.12.4 `mobile/ios/build.rs`). Fixed in code: `npm run ios:build` now copies it and
     reports whether the signed app and its provisioning profile carry it. Not fixable in code: the
     grant itself (Account Holder; "Default browser entitlement request" form) and enabling it for
     the App ID. **[verify]** on device: the build script's report, then the Settings list.
103. **[verify] Entitlement sync script.** `scripts/ios-entitlements.sh` uses PlistBuddy
     (`Delete`, then `Merge`) and `plutil -lint`; written without a Mac, not yet run. The build
     check reads `codesign -d --entitlements - --xml` (older Xcode: `:-`) and
     `security cms -D -i embedded.mobileprovision`.
104. **[decide] Blocked list scope.** Matching ignores the query (so a search for "reddit.com" is
     not blocked) and frames inside pages (embedded videos still play). Private tabs are blocked
     too. The list is a file in the app's container, so it is a commitment device, not a lock.
105. **[verify] Passage typing on iPad.** The chrome accepts only one-character `insertText` and
     `deleteContentBackward` input events, and reverts anything else (paste, drop, predictive
     text, dictation, the double-space full stop). Assumed from WebKit's Input Events support; check
     on device with the software keyboard and a hardware keyboard.
106. **[verify] Attached URL bar.** On iPadOS the bar's height includes the home-indicator inset
     (`env(safe-area-inset-bottom)`); with the software keyboard up, pages and the bar behave as
     they did with the pill (the keyboard is over both).
107. **[decide] Tab favicons and privacy.** Each site visited in a non-private tab now has its
     `favicon.ico` fetched once (from the sandboxed favicon view, no cookies) and the host is
     stored in `icons-v3/` until Settings → Cache is cleared; before, only pinned sites were. The
     site already saw the visit, so the extra request reveals little, but the stored icons are a
     list of hosts visited that history clearing does not remove.
108. **[verify] ⌘T sometimes does nothing** (reported 2026-11-04). Not reproduced from the code.
     Now logged per route (Menu → Console): if a press that did nothing has no
     `shortcut new_tab` line, the key never reached Snorkle's key command (most likely the page,
     or the chrome's web view with nothing focused, consumed it); if it has one, the palette
     failed to open.
109. **[verify] Trackpad scrolls go sideways or Back on iPadOS** (reported 2026-11-04; Snorkle only,
     not Safari; touch scrolling is fine; recent). Not explained by the code: no injected script
     handles wheel or scroll in a way that redirects it, view modes off changes nothing, and the
     page-scale transform is a uniform scale. Candidates added in the last updates: the root
     view's hover recognizer (edge tab, 2026-11-03), the page-scale transform (2026-11-03), pull to
     refresh (2026-11-01). Debug builds now log each pan (scroll probe): a sideways gesture or a
     held Shift means the input is wrong before WebKit; a vertical gesture with a sideways page
     move or a Back navigation points at WebKit or our view setup. Settings → General → Swipe
     between pages turns WebKit's back swipe off for diagnosis. Updated owner report 2026-11-04:
     neither that setting nor Pull to refresh fixes scrolling. It also fails in the chrome's
     Settings modal. Portrait works; returning to landscape breaks it again. A horizontal trackpad
     gesture was logged as a vertical pan (x 0, y nonzero), with no modifier keys held. This points
     to an orientation mismatch before the individual web views, not page scrolling code or a
     held Shift key. The owner tested the explicit `UIApplicationSupportsIndirectInputEvents`
     opt-in (`9cb5dd3`): **no improvement**. Horizontal gestures still report vertical pans.
     Next candidate: declare a single-window `UIApplicationSceneManifest` with `TaoSceneDelegate`.
     In pinned tao 0.37.2, the manifest makes startup wait for scene connection, and the window is
     attached to that scene before its root controller is installed. Without it, startup takes the
     legacy application-delegate path. This may resolve a scene/window coordinate mismatch but is
     **not yet verified on an iPad**. `ios:build` checks the scene declaration in the actual IPA.
     Debug scroll logs now include live scene orientation and pan vectors in window coordinates.
     See `tests/device/trackpad.md`, including lifecycle and external-link checks. If this also fails,
     compare those vectors and inspect the root hover recognizer before considering an explicit
     orientation-aware indirect-input correction; swapping page offsets alone would miss Settings,
     nested scroll areas, inertia and history gestures.


## Sidebar UI and favicons (2026-11-04)

- **[verify]** On iPad and Mac, confirm the image-only hidden WebKit snapshot
  shows declared SVG/PNG/ICO favicons. Check claude.ai, laurieanderson.com and
  springer.com after the icons-v4 migration; this cloud environment cannot reach
  those sites. Snapshot format/transparent rendering is only type-checked here.
- **[verify]** Test Cmd-click on the fixed sidebar divider with Magic Keyboard,
  plus ordinary dragging, and domain close-all in normal/private tab groups.
- **[verify]** Send a chat with each configured provider using Default and a
  non-default effort. Anthropic capability parsing uses the provider SDK schema;
  no API credentials are configured here. OpenAI uses explicit known model
  capabilities; unrecognized models retain Default until their support is known.

## Dark loading and navigation follow-up (2026-11-06)

- Verify black native page canvases and the document-start dark-mode cover on
  physical iPad/macOS during reload, back/forward restoration and app resume.
  The cover is removed by the existing dark detector; no timer exposes an
  unchecked page. This cloud environment cannot verify compositor timing.
- Verify lazy-loaded media remains hidden until deliberate hover on affected
  sites. Media selectors now outrank ordinary site rules and DOM insertions
  refresh pointer-reveal state; custom shadow-root players still need site testing.
- Check New Tab centering with either sidebar docked, result priority, history
  opening a fresh tab, bookmark movement, and deselection while a text read is pending.

Header View follow-up: device-check black hidden media on both inverted light
sites and sites with their own dark theme, including lazy placeholders and
hover reveal. Run Detect Headers again to generate page-specific snippets;
verify provider output on a long article and a sectioned home page. Existing
site selector rules alone do not trigger paid summary requests on navigation.

URL bar / refresh follow-up: verify two tabs retain independent attachment
settings after restarting; verify Cmd+R and the button interrupt a slow load
and reload from origin on iPad/macOS. Media brightness now halves RGB before
counter-inversion, visually equivalent to a 50% black overlay with unchanged
alpha. Test hover reveal for video compositing on device. The NASA Mars article
URL reported in session is blocked by this environment's network policy; local
DOM checks cover white article panels inside dark roots, fully dark pages,
and backgrounds that change after load. Live NASA verification is pending.

## Start page, tab switching and Define (2026-11-08)

- **[verify]** ⌘⇧] / ⌘⇧[ on iPad (UIKeyCommand input `]` / `[` plus Shift, as ⌘⇧\ matches `\`)
  and on macOS (key monitor, `charactersByApplyingModifiers` gives `]`), with a page, the chrome
  and nothing focused, on a US and a non-US layout. Users who had bound either combination to
  another shortcut get the clash error and the defaults.
- **[verify]** Launch on device: the start page shows with its input focused (on iPad without a
  hardware keyboard this raises the software keyboard), no restored page loads until chosen, and
  resuming from the background adds no tab. If iOS terminates the app in the background, the next
  open is a launch and does add one.
- **[verify]** A cold launch from a link in another app opens only that link (no start page) when
  iOS delivers the URL before setup finishes; if it arrives later, an empty start tab remains.
- **[decide]** Choosing another tab, pin or bookmark from the start page closes the empty tab
  (Chrome's behaviour); ⌘T always opens another empty tab, also from an empty one.
- **[decide]** "A new tab in the AI chat sidebar" was implemented as a new chat in the chat panel
  (the panel has one conversation per browser tab and an archive, not tabs of its own), bound to the
  start page's tab and kept when that tab then navigates.
- **[verify]** Define with each provider: reply format and cost; checked here only against a mock.

## Dark mode: sections kept dark (2026-11-08)

- **[verify]** On device (WebKit), on sites with dark headers, footers, hero bands and code blocks:
  they keep their dark colour and their text stays readable; white cards inside them turn dark.
  Checked here only in Chromium on a test page.
- **[verify]** Cost of the scan (≤ 4,000 `getComputedStyle` calls per pass, at most every 0.5 s on
  pages that keep changing) and of many filtered elements (each is a compositing layer) on long
  pages, on an iPad.
- **[decide]** A dark section that contains a `position: fixed` element is left inverted (bright),
  since filtering it would re-anchor the fixed element to the section. Backgrounds drawn with
  images or gradients are not considered, only background colours.
- Double inversion (`invert` + `hue-rotate(180deg)` twice) is not exact for saturated colours: a
  pure red image shows slightly desaturated, the same as images were already shown on inverted
  pages.

## Links to apps (2026-11-09)

- **[verify]** On iPad with the Google Docs and Sheets apps installed: following a link to a doc or
  sheet loads it in Snorkle (default "Browser"); ⋯ → Open in App opens it in the app; with
  "Automatic" it jumps as before. Also check a site without an app (toast, nothing opens).
- **[decide]** `_WKNavigationActionPolicyAllowWithoutTryingAppLink` is undocumented. It is an enum
  value passed to a public delegate method, not a private selector, and Chrome for iOS relies on it
  (WebKit bug 216624), but App Review could object; without it the only public way to keep a page in
  the browser is to cancel and reload it, which is not equivalent. Current WebKit handles it (it
  skips the app and goes on to load); re-check on each iPadOS release in case it is removed.
- **[decide]** No prompt before the jump: iOS cannot say whether an app claims an address without
  opening it, so the app is offered from the ⋯ menu instead of asked about on each link.

## Sidebar rows, ⌘-click Back, Save for Later (2026-11-09)

- **[verify]** Save for Later on iPad and Mac: the thumbnail matches what the tab showed (view
  modes included); saving a tab that is not on screen (from its sidebar row while another tab is
  shown) may give no thumbnail, since WebKit may not draw a hidden view (then the site's letter is
  shown). Thumbnail size and JPEG quality (320 pt, 0.6) are guesses to tune.
- **[decide]** Bookmark and Recover both remove the page from Save for Later (as bookmarking a tab
  moves it into the bookmark); clicking a thumbnail also recovers it.
- **[decide]** Back from a ⌘-clicked tab loads the opener's page as a new entry (WebKit cannot
  prepend history to a new web view): afterwards Back returns to the link's page, not Forward. The
  alternative, copying the opener's `interactionState`, would also bring its older history and load
  the opener's page first.
- **[verify]** Hover-only row buttons with a Magic Keyboard trackpad on iPad (pointer hover) and on
  touch alone (active row only).

## Links sent to Snorkle (2026-11-09)

- **[verify]** On iPad and Mac (installed build): `snorkle-https://example.com`,
  `snorkle://open-url?url=…` and `snorkle://example.com` from Safari, Notes and Shortcuts each open
  one new tab, cold and warm launch. Tauri delivers custom-scheme URLs through the same
  `RunEvent::Opened` as http(s) links (assumed from the macOS `application:openURLs:` and iOS
  `openURLContexts` paths; not run here). On iPadOS the generated Xcode project must carry the
  plist's `CFBundleURLTypes` (as for http/https).
- **[decide]** Scheme names: `snorkle`, `snorkle-http`, `snorkle-https`. Another app could claim the
  same names; iOS then picks one of the apps, undefined which.


## Define inline, tab order and labels, Edit, Copy, Save for Later archives (2026-11-09)

- **[verify]** Save for Later archives on iPad and Mac (nothing here was run on Apple hardware;
  the capture scripts were run in Chromium against a local test page, the archive format against
  Python's `plistlib`). Assumed from WebKit's source (`WebLoaderStrategy::scheduleLoad` →
  `DocumentLoader::scheduleArchiveLoad`; `disallowWebArchive` lets `loadData:` archives through in
  the main frame): a web archive loaded with `loadData:` and scripts on runs the page's scripts,
  and WebKit answers their requests (scripts, styles, fonts, images, `fetch`, `XMLHttpRequest`)
  from the archive when it holds the URL, else from the network. Check on a real article
  (interactive piece, a Next.js site, a page with web fonts) in airplane mode.
- **[verify]** `callAsyncJavaScript` in the default client world: `fetch` there uses the page's
  origin and cookies (same-origin resources) and `performance.getEntriesByType('resource')` sees
  the page's loads. Cross-origin resources without CORS headers cannot be read by the script; they
  come from WebKit's own archive of the page (`createWebArchiveData`), which holds what the
  document references, not what scripts fetched. A cross-origin data request without CORS is
  therefore missing offline.
- **[verify]** POST requests, WebSockets, service workers and media larger than 15 MB are not
  archived; pages that need them degrade offline (as in thedailyprophet). Pages whose HTML could
  not be fetched again are saved as WebKit's copy of the live document and shown with
  JavaScript off.
- **[verify]** Back and forward between pages of a saved copy are left to WebKit (links open pages
  from the archive as new entries). Going back to an archive entry WebKit no longer holds in its
  page cache may reload it from the network, i.e. fail offline. A session restored after a
  relaunch reopens a saved copy's tab as the live page.
- **[decide]** Saved copies have their own tabs (2026-11-09, owner: "normal tabs should operate
  normally"): unlisted, shown as their card in Save for Later, not restored at launch; links that
  leave the archive open in a new ordinary tab. Script navigations out of an archive are cancelled,
  so a page that redirects itself on load stays on the saved copy.
- **[verify]** Thumbnails in light mode with images and colour: view modes are taken off the loaded
  page only (its settings and installed scripts untouched; before 2026-11-09 they were turned off
  for the tab, which could leave a popup sharing its content controller without hidden media) and
  its view drawn light 1.5 s before the snapshot. Check that 1.5 s is enough for images to
  fade in and background images to load, and that dark mode's inversion is fully removed by then;
  the page visibly changes for that moment before the tab closes.
- **[decide]** Clicking a saved page's thumbnail opens its saved copy (it stays in the list);
  Recover opens the live page and removes it, as before. "+" opens the saved copy with scripts off
  (so script-driven links are plain links) and link taps choose pages on the same host (at most 30
  pages per saved page); Add loads each chosen page live in that tab, saves it into the same
  archive and shows the saved copy again. Pages a site loads only through scripts (single-page
  app routes without real links) cannot be chosen this way.
- **[decide]** Limits: 15 MB per resource, 80 MB per saved page (all its pages), 1 GB for all
  archives (the oldest lose their archive first and keep address, title and thumbnail), 1,500
  resources, 90 s per capture.
- **[verify]** Emoji in the Edit dialog on iPad: the dialog is no longer inside the sidebar (whose
  flyout could hide when the system emoji picker appeared, taking the field with it; assumed cause,
  not reproduced), and a grid of common emoji fills the field without the system picker.
- **[verify]** Define's spelling check depends on the model following the `SPELLING:` instruction;
  a model that defines a misspelling directly still gives a definition (no question is asked).
- **[decide]** Dragging a tab onto the top or bottom 30% of another row moves it there; the middle
  pairs them in split view, as before. A split half dropped between rows leaves its pair. Same-site
  groups are still drawn at their first member's position, so order inside a group follows the
  drag but a group does not split.
- **[verify]** The Copy button sits beside Share inside the address field; with a narrow address
  field (narrow windows), check the address is not hidden by the two buttons.

## Hidden media lost on reload (reported 2026-11-09, nytimes.com)

- **[verify]** Cause found in code, not reproduced on a device: tabs opened by a page share their
  opener's content controller, and per-tab scripts were installed on it in hash order, so a page
  that reloads itself could come back without hidden media (most easily after saving the opener
  for later, which turned its modes off). Fixed by installing one deterministic set per shared
  controller (`scripts_on`) and by no longer changing a tab's modes for Save for Later's thumbnail.
  If images still show on nytimes.com with hide images on, note whether the tab was opened from
  another tab, and the console (Browser entries) around the reload.
- **[decide]** With different modes on tabs that share a controller ("Disable for this tab" on one
  of them), later loads in all of them follow the app-wide modes; the change still applies at once
  to the page loaded in that tab.

## Hide media and video (reported 2026-11-09, nytimes.com inline video)

- **[verify]** Assumed cause, as for dark mode (65): WebKit drops a filter set on a playing
  `<video>` itself but applies one on an ancestor. Hide media now grays each video's frame
  (`data-snorkle-video-box`) instead. Checked in Chromium (marks, debounce, reveal, turning off),
  not on WebKit. NYT's inline video is `<nyt-betamax>`, a web component whose poster and video live
  in its shadow roots: it is now grayed as a player, and media in shadow roots (up to four deep)
  gray their frame in the document and are paused unless pointed at. Checked in Chromium with a
  mock of its structure, not on nytimes.com. Closed shadow roots are still out of reach.
  "Today's Videos" (the video feed) is drawn inside shadow roots, so the hide-media rules are now
  adopted into each open shadow root as a constructed stylesheet (assumed: WebKit lets the client
  world construct and adopt a sheet into a page's shadow root, and the page's CSP does not block
  it). A component that later replaces its `adoptedStyleSheets` loses the sheet until the next
  pass (at most 2 s). Not covered: a video with no ancestor near its size (it keeps the filter on
  itself), videos in closed or nested shadow roots, or in an open shadow root whose host is much
  larger than the video. On the device: NYT homepage loops and article videos, playing and
  paused, pointed at and not; in Web Inspector the frame should carry the attribute.
- **[decide]** A gray frame covers the player's own controls and captions too (they sit inside
  the frame); pointing at the video shows them.

## Google Docs: no typing after a trackpad click (reported 2026-11-10, iPad)

- **[verify]** Owner's finding: touching the document connects the keyboard, clicking with the
  trackpad does not; after one touch the trackpad works. Fix: the pane's tap recognizer
  (`gestures::TapFocus`, which also sees trackpad clicks) now makes the page's web view first
  responder when it is not. It runs when the click ends, after Docs has focused its hidden text
  target, so it relies on WebKit focusing the page again on becoming first responder and, with a
  hardware keyboard attached, starting the input session then (assumed from WebKit's
  `_elementDidFocus` rules; WebKit sources were not reachable from the session). Check on the
  iPad: open a document from the start page or a pin, click into it with the trackpad, type.
  Also check that clicking a page while the find bar or chat input has focus moves typing to
  the page (intended, as in Safari).
- **[decide]** Hide media grays `<canvas>`, and Docs draws its text on canvases (since 2021), so
  with hide media on, a document's text shows only under the pointer (never with touch alone).
  Sheets' grid is also a canvas. Options: exempt canvases on docs.google.com, or turn hide media
  off for that site. Not changed.
- **[decide]** EasyList exempts docs.google.com, drive.google.com, gmail.com, github.com, figma.com
  and others (169 `$generichide` lines) from generic element hiding; Brave's `adblock` 0.13.5
  rejects those rules in content-blocking conversion (`NetworkGenerichideUnsupported`), so all
  13,977 generic hiding selectors apply on those sites. Not found to break Docs; emulating the
  exemption would mean an `unless-domain` list on the generic `css-display-none` rules. Not
  changed.

## Notebook, conversations, dark pages, arrow shortcuts (2026-11-15)

Nothing in this round was built for or run on Apple hardware. The chrome's new UI (Notebook,
confirmation placement) was exercised in Chromium with a mocked Tauri bridge; the page scripts
(Notebook watcher, conversation capture, dark-page detector) in Chromium against synthetic pages.
The live sites were not reachable or not signed in from this environment.

- **[verify] Pages no longer follow the app's appearance** (replaced 2026-12-31: pages follow the
  system's setting; see the last section). A content view without dark pages
  mode is now forced light (`overrideUserInterfaceStyle` Light / `NSAppearanceNameAqua`) with a
  white canvas; before, it inherited the window's style and, on iPadOS, drew
  `systemBackgroundColor` (black in dark appearance) under pages without a background of their
  own. Check with Settings → Appearance → Dark and dark pages off: plain pages are white, sites
  with a dark theme are light.
- **[verify] Dark pages mode gives sites their dark theme first** (no longer, 2026-12-31: the system
  does; the 0.6 s wait is gone). Turning the moon on for a
  loaded page sets the view's dark appearance a moment before the detector runs; the detector
  now waits (≤ 0.6 s, page hidden) for `prefers-color-scheme: dark` to match, and re-checks when
  the preference changes, when the root's or body's class/style/theme attributes change, and
  after their colour transitions end. Assumed: WebKit fires the `MediaQueryList` change event in
  a page when the web view's appearance changes. A site that reads the preference only once at
  load still needs a reload. `<meta name="color-scheme">` now counts as opting in.
- **[verify] ⌘← / ⌘→ / ⌘↑ / ⌘↓.** iPadOS: the arrow key commands use UIKit's
  `UIKeyInput…Arrow` inputs with priority over system behaviour; they are withdrawn from
  `keyCommands` while text is being edited (a page's focused field, reported by the selection
  watcher, or the chrome's), so text fields keep ⌘← (line start) and the others. Assumed: UIKit
  asks `keyCommands` again after the cache is cleared (it is rebuilt on the next key press), and
  `document.hasFocus()` in a page is false while another view is first responder. macOS: the
  key monitor maps key codes 123–126 and lets arrow bindings through while editing. A focused
  frame (`<iframe>`) counts as editing (its inside is not visible to the watcher), so ⌘← does not
  go back while an embedded frame has focus. On a page with no field focused, ⌘↑ / ⌘↓ now
  detach/attach the URL bar instead of scrolling to the top/bottom (owner request).
- **[decide] AI conversations (Save for Later on chatgpt.com, claude.ai, gemini.google.com).**
  The saved copy is a page of the conversation's turns rebuilt from the rendered document, not
  the site's app. Asking the site for a share link was not done: it publishes the conversation
  on the provider's servers and the shared page is the same kind of app. Selectors (ChatGPT
  `[data-message-author-role]` or its "You said:/ChatGPT said:" labels; Claude
  `[data-testid="transcript-row"]` with `user-message` / `assistant-message`; Gemini
  `user-query` / `model-response`) come from two open-source exporters updated in October 2026
  (tronicum/inkpour, 123tervil/AI-Conversation-Exporter) and will break when the sites change;
  then the copy falls back to WebKit's copy of the live document with scripts off. The capture
  scrolls the thread (up to 20 s loading earlier turns, then about 0.25 s per 80% of a screen,
  75 s in all), since ChatGPT and Claude keep only the turns in view in the document; the reader
  sees the thread scroll, and the tab closes as before. Not captured: collapsed reasoning,
  Claude's artifacts panel, files that are not images, images over 1.5 MB (5 MB in all) held as
  `blob:` URLs. Images held as http(s) URLs come from WebKit's archive when WebKit has them.
  MathML (from KaTeX's hidden MathML) is shown by WebKit's MathML support.
- **[verify] Notebook clips.** `takeSnapshotWithConfiguration` with `rect` is assumed to take the
  rectangle in the web view's bounds coordinates, top-left origin on both platforms (AppKit's
  `WKWebView` is flipped); the page reports visual-viewport CSS pixels, converted with
  `bounds.width / visualViewport.width`, which is assumed to hold under the iPadOS page-scale
  transform and pinch zoom. For a clip the page is shown without its view modes for 0.32 s
  (black and white, hidden media and the dark inversion are removed; the appearance is not
  changed), which is visible as a brief flash; lazy images that never loaded stay empty.
- **[verify] ⌥-click and ⌥-drag in pages.** The watcher uses pointer events with `altKey`. On
  macOS, ⌥-click on a link would download it in Safari; here it is cancelled (capture-phase
  handlers in the client world) and picks the link's sentence. Pages that handle ⌥ themselves
  (editors, maps) lose ⌥-click and ⌥-drag to the notebook. On iPadOS this needs a hardware
  keyboard; touch alone has no ⌥ (the notebook's scissors work with a finger). Assumed:
  `Intl.Segmenter` (sentence) and `document.caretRangeFromPoint` are available in WebKit 26.
- **[decide] Notebook and private tabs.** Nothing from a private tab is captured (quotes, clips,
  the quote button), and strokes written while a private tab is shown keep no address. The
  notebook itself stays usable in private browsing.
- **[decide] Notebook size.** The whole notebook is one JSON file (clips inline, two JPEGs each),
  written a moment after each change once the pen pauses, refused over 64 MB. A notebook of a
  few hundred clips will make each save slow; splitting images into their own files would fix
  that if it matters.
- **[gap] Notebook vs zotero-helper.** Not ported: the floating, edge-docked window and its icon
  (it lives in the right panel), auto-shift (a PDF two-page mode), Apple Pencil double-tap
  (no UIKit `UIPencilInteraction` reaches the chrome's web view). The scroll link follows the
  page shown (it glides to what was written about the current address) instead of PDF pages.
- **[verify] Dragging from pages into the Notebook (2026-11-16).** Assumed: WKWebView fires
  `dragstart` in the page (the client world hears it) for a dragged selection and a dragged image
  (iPadOS: a long press then a move, or a trackpad drag; macOS: dragging the selection or the
  image), and the chrome's web view receives HTML5 `dragover`/`drop` for a drag from another web
  view in the same window once Tauri's file-drop handler is off (macOS; wry has none on iOS). Also
  assumed: with the chrome's `dragover` cancelled and `dropEffect` "none", WebKit does not load a
  dropped link or file in the chrome. The image's box is taken when the drag starts; if the page
  scrolls during the drag, the clip shows what is there at the drop. The image watcher's
  `-webkit-touch-callout: none` on images is assumed not to stop iPadOS from dragging them.
- **[gap] Notebook search does not read handwriting (2026-11-16).** It finds typed notes, quotes
  and the page each item came from. Reading handwriting would need recognition the chrome does not
  have (iPadOS Scribble works only while writing into a text field; Vision's text recognition
  would mean sending the pad's strokes, drawn as an image, to native code). **[verify]** ⌘F / ⌘G
  reach the notebook's search only while its panel holds the keyboard focus (a press in it gives
  it); on iPadOS the shortcut arrives as a native key command and the chrome checks its own focus.

## Round 3: capture mode, ⌥ stage, clip text, link titles, copy/paste (2026-11-16)

- **[verify] Capture mode on the real sites.** The owner found the automatic sweep missed earlier
  messages on all three sites. Capture mode leaves the scrolling to the reader and notes every
  turn the site adds to the document (DOM changes and scroll events, every 0.3 s at most). Checked
  in Chromium against simulated threads (virtualised, rows added out of order; lazily loaded
  older turns; repeated identical messages), not on the live sites. Assumed: the turn selectors
  from round 1 still match; WebKit delivers scroll events from the sites' inner scrollers to a
  capture-phase document listener in the client world.
- **[verify] The ⌥ cover.** Held ⌥ is seen from `keydown`/`keyup` while the page has focus and
  from `altKey` on pointer moves otherwise; if ⌥ is released without moving the pointer while
  another view has focus, the cover stays until the pointer moves. While ⌥ is held, the wheel
  scrolls the page's main scroller only (the cover is over inner scrollers). Pages whose own
  shortcuts use ⌥ lose them to the cover while it shows.
- **[verify] Vision through `msg_send!`.** `webkit/ocr.rs` calls `VNRecognizeTextRequest` and
  `VNImageRequestHandler` by name (no binding crate in the graph); selectors and argument types
  were written from Apple's headers and type-check, but were never run. An Objective-C exception
  is caught; a wrong signature that does not throw would be undefined behaviour. Recognition runs
  synchronously off the main thread, after the clip is drawn (adding its time to each clip).
- **[decide] Link titles fetch the linked page** (cookie-free) when the user sends a link to the
  notebook: the linked site sees a request from the user's address. Pages that need sign-in give
  their sign-in page's title; then the link shows that title (or the host when there is none).
- **[verify] Paste.** ⌘V in the notebook focuses a hidden text field so the system's paste lands
  there and its `paste` event carries the text (no clipboard permission prompt). Assumed: moving
  the focus in the `keydown` handler makes WebKit paste into the new field on both platforms.
  Pictures on the clipboard are not pasted (the chrome decodes no images it did not make).
- **[verify] Quote linker marks.** The owner saw sentences stay marked while dragging; not
  reproduced in Chromium. Fixes: one `Highlight` object is reused and cleared, a mark call still
  under way when the drag ends is followed by one that clears it, and the page ignores mark calls
  for 0.3 s after a drop or leave. The hover point now includes the visual viewport's offset
  (pinch zoom).
- **[verify] Flyout sidebar over a page with a right panel open** (owner's bug: a blank area over
  the page). The host merges overlapping holes into their bounding rectangle; the pill, moved left
  by the right panel, overlapped the flyout's hole. The chrome now cuts its floating holes at the
  flyout's edge. Other overlaps between floating holes (a popup over the pill) still merge.

## Round 4: capture finds nothing, selection drags, stage selection, share (2026-11-16)

- **[verify] Conversation markup.** The owner saw capture mode count no messages. The live sites
  could not be reached from the build environment. Reports from other projects (October and
  November 2026) say logged-in ChatGPT no longer renders `data-message-author-role`; messages are
  `[data-content-search-unit-key]` units keyed `…:user` / `…:assistant`, grouped in
  `[data-turn-key]`, with `[data-user-message-bubble]` and
  `[data-markdown-text-style="assistant-message"]`, and the previous thread's nodes may stay in
  the document, hidden. Claude's replies are reported as `[data-testid="assistant-message"]` or
  `.font-claude-response`. The turn finder now tries those forms (newest first, then the
  earlier ones), skips hidden nodes and orders `display: contents` wrappers by their contents.
  Checked in Chromium against simulated pages of each form; not on the live sites. If a site
  changes again, the bar says no messages were found and Save keeps the page as shown.
- **[verify] ⌥-drag of a selection.** Over the page's selection the cover lets presses through,
  so WebKit's own drag of the selection starts (assumed: ⌥ held does not stop WebKit dragging a
  selection on macOS; it may make the drag a copy). A press there that does not drag re-selects
  the same range after the click and opens Send to Notebook. Checked in Chromium.
- **[verify] Stage resizing selected text in WebKit** (not seen in Chromium). While a stage is
  up or being drawn, a style element makes everything on the page unselectable, the stage's box
  and corners are unselectable, and presses on them have their default prevented.
- **[decide] Share in a narrow address field.** When the field is narrower than about 210 pt,
  share and copy are hidden so the address stays readable; share is then not reachable from
  the address bar.

## Round 5: clips not reaching the notebook (2026-11-16)

- **[verify] Clips.** The owner saw the clip stage work but nothing arrive in the notebook. Not
  reproduced in Chromium (the page, chrome and notebook parts work there); the cause was not
  found. Round 3 put two steps in front of every clip, neither run on a Mac: reading the page's
  text in the region (waited for up to 4 s) and on-device text recognition (synchronous, no time
  limit; a stall there would hold the clip with no message). Now the clip goes to the notebook as
  soon as the picture is drawn (page text waited for ≤ 1.5 s); recognition runs afterwards on a
  thread of its own (≤ 20 s) and its words are added to the clip's text when they come. A
  "Clipping…" notice shows if a clip takes longer than 0.6 s, the stage's Clip and × also act on
  a plain click (in case WebKit gives them no pointer release), and each step is logged in the
  console (Record on): the clip report arriving in the chrome, the region, the page text length,
  the picture's size or its failure, and recognition's result or time-out.

## Round 6: small changes before the end of the session (2026-11-16)

- **[decide] Drawing without a pencil.** Only a pencil draws now; a mouse or trackpad drag pans
  (holding still first selects, as a finger does). On a Mac nothing draws ink any more; the eraser
  and lasso tools still work with a mouse when chosen. A modifier (for example ⇧-drag to draw)
  could bring drawing back to the Mac if wanted.
- **[verify] Focus follows the pointer over the notebook** (macOS only). Entering takes keyboard
  focus from a page (remembered) unless a text field elsewhere in the chrome (the address bar,
  find, chat) is being typed in; leaving gives it back unless something else was clicked
  meanwhile, or a typed note is still open (it keeps the focus until done). A printable key over
  the canvas begins a note at the pointer; on iPadOS (no way to find the first responder to give
  back) focus does not follow the pointer. Assumed: WebKit gives the chrome pointer events with
  the right `pointerType` (`mouse`) for a trackpad on macOS.
- **[verify] ⌥ on the copy button.** macOS reports ⌥ from a flags-changed monitor, so the arrow
  shows while ⌥ is held whatever has focus; on iPadOS only the chrome's own key and pointer events
  show it (⌥ held while the pointer moves over the button, or with the chrome focused).
- **[verify] Try Again.** The failed address is loaded as if typed (it goes through the policy
  again); a certificate failure still reloads the way it did. Only checked in the core's tests.

## Summary view; ⌥ with ⇧; ⌥ dims only while dragging (2026-11-16)

- **[decide] Opening the summary view asks the AI at once.** Pressing the button on a page without
  a summary sends the page's text (as numbered blocks, ≤ 40,000 characters) to the Summary View
  service right away, as pressing Send does for the chat; after the tab moves to another page the
  panel asks first ("Summarize “title”?"). If opening should also ask first, `setSummary` in
  `ui/chrome/` is the one place to change. Private tabs are summarized like any other (nothing
  is stored), as with the page chat.
- **[decide] What counts as a new page.** The summary is dropped when the tab's address changes,
  ignoring the fragment (`#…`), so jumps within a page keep it. A reload of the same address keeps
  it too; single-page apps that change content without changing the address keep a stale summary
  until Summarize again (the sparkle button).
- **[verify] Block reading in WebKit.** `summary::blocks_js` relies on `checkVisibility`
  (Safari 17.4+; falls back to `getClientRects`), `getComputedStyle(…).display` per ancestor
  (cached per read) and a `TreeWalker` over at most 200,000 nodes. Checked in Chromium on a test
  page (navigation, buttons, scripts, SVG, `display:none` and `visibility:hidden` skipped; inline
  and inline-block text merged into its paragraph); not on long real pages or in WebKit. Text in
  closed shadow roots and iframes is not read. A page whose text the walk visits in a different
  order from how it looks (CSS reordering, absolutely placed columns) is summarized in DOM order.
- **[verify] Anchoring.** Points name the blocks they come from by number; the model may cite a
  nearby block instead of the exact one. Clicking scrolls to the first named block and highlights
  each. If the page was reloaded or redrawn (any element gone), it is read into blocks again and
  the numbers are used against that reading: right when the content is unchanged, off when blocks
  were added or removed above. The click is fire-and-forget: nothing tells the panel when a block
  could not be found.
- **[verify] ⌥⇧ word selection.** The watcher no longer treats ⌥ as the notebook's while ⇧ (or ⌘,
  ⌃) is down: ⇧ pressed while ⌥ is held removes the cover, ⇧ let go with ⌥ still held brings it
  back. Checked in Chromium (no cover, a ⇧⌥-drag selects text, ⇧⌥-click sends nothing); the
  macOS behaviour itself (⌥⇧← / ⌥⇧→ extending by word in WebKit) was not run here. Nothing native
  intercepts ⌥⇧ arrows (app shortcuts always include ⌘).
- **[verify] ⌥ dims only once a drag begins.** Holding ⌥ shows the crosshair cover without the
  grey fade; the page dims when the drag has moved 6 pt (the stage's shade around its box). Clip
  mode (the scissors) keeps its slight grey fade, since nothing else shows that it is on; say if
  that should go too.

## Night vision (2026-11-17)

- **[verify] WebKit draws the two layers as Chromium does.** Night vision draws each pixel's
  luminance in red alone: a full-viewport layer with `backdrop-filter: grayscale(1)` under one of
  pure red with `mix-blend-mode: multiply` (pages: the root's `::before`/`::after`,
  `viewmodes::NIGHT_CSS`; the chrome: two fixed `div`s). Checked in Chromium on test pages
  (plain, black and white, dark pages inverted, a dark page with a transparent root, a modal
  `<dialog>`): every pixel came out with green and blue at 0 and red at the luminance, and dark
  pages' inversion moved into the backdrop filter gave the same picture as on the root. Not run
  in WebKit, on a Mac or an iPad: `backdrop-filter` on the root's pseudo-element, its sampling of
  video, canvas and cross-origin frames, and its cost on long pages while scrolling are
  unverified. SVG `url()` filters were ruled out (WebKit's accelerated filter path and
  `backdrop-filter` do not take them).
- **[verify] What it cannot reach.** Native UI is drawn outside both web views: context menus,
  the share sheet, the keyboard, the status bar, text selection handles and the caret (UIKit
  tint), alerts and full-screen video (AVKit). Top-layer elements in a page (modal dialogs,
  popovers, full screen) are drawn over the root's layers; each gets its own red multiply, which
  removes green and blue but does not keep brightness as luminance (pure blue goes black), and a
  page's `::backdrop` colour is not changed. A page's own `html::before`/`::after` are replaced
  while it is on.
- **[decide] Save for Later keeps it.** The 1.5 s plain preview before a Save for Later thumbnail
  leaves night vision on (so the page does not flash in colour in the dark), so the thumbnail is
  red. If the thumbnail matters more, `viewmodes::plain_js` is the place to take it off.
- **[decide] The canvas past a light page is red.** While night vision is on, a content view's own
  canvas (shown before a page paints, and past its edges when pulled) is pure red over light
  pages and black with dark pages, as night vision draws white and black. Black for both would
  give less light at the cost of a mismatch at the edges.


## Download progress, closing a split half, Done, Save for Later actions (2026-11-19)

- **[verify] Download progress in the toast.** While files download and Downloads is closed, the
  toast above the pill shows "Downloading “name” 42%" (or "Downloading 3 files"; the received size
  and a sliding bar when a server sends no length) with a bar along its bottom; when one finishes
  or fails it says "Downloaded “name”" / "Download failed: name" with **Show in Downloads**, for
  8 s. Rust no longer sends its own start and end toasts (`state.rs`); the chrome works both out
  from the `downloads` events (a download is announced only if it was seen running). Another
  message takes the toast while it shows and hands it back when it hides; Save for Later's
  progress keeps priority. The toast is a hole over the page for as long as a download runs.
  Checked in Chromium with a stubbed bridge (start, progress, a plain toast over it, two at once,
  one finishing, the link, the panel open, a failure); not run in WebKit or with real downloads.
- **[decide] No link while it runs.** The request was a link once a download completes; the
  progress toast has none (the menu's Downloads item still works). Say if the running toast should
  open Downloads too, or offer Cancel.
- **[verify] ⌘W on a split half shows the other half** (`Browser::close`): the partner becomes the
  active tab, full width. Before, the tab after the closed one in the list was shown, which after
  ⌘S (the new half sits right after the tab it split from) was usually an unrelated tab.
  `closing_the_focused_half_shows_the_other_half` covers both ⌘S and dragged pairs.
  Reported the same day as still going "to the next bookmark up the chain": that is exactly what
  the core did *before* this change when the split was made from a bookmark's tab (the new half
  sits between that bookmark's tab and the next one's);
  `closing_a_half_split_from_a_bookmark_shows_the_bookmark_not_the_next_one` fails on the old
  core and passes now. Not yet confirmed on a build that includes it. If it still happens there,
  Menu → Console shows whether one press arrived twice ("shortcut close_tab via …" twice without
  "same press, already handled"), which would close the remaining half as well.
- **[verify] Done on History and Downloads** is solid and high-contrast (`.button.done`: the
  text colour as its fill), and the heading row with it stays at the top while the list scrolls
  (sticky, reaching into `#surface`'s 24 px top padding). Escape still closes both. The Done
  buttons of Settings and Site Scripts are unchanged.
- **[verify] Save for Later actions only on hover.** A click on a thumbnail left the focus on it
  (Chromium and WebKitGTK focus a clicked button; Apple's WebKit is not expected to), and
  `:focus-within` then kept that card's actions up after the pointer left; only keyboard focus
  shows them now (`:has(:focus-visible)`). On touch-only devices (`any-hover: none`) they showed on
  every card; now only on the card whose saved copy is open, as tab rows do on the active tab, so
  a card's actions there need its copy opened first. **[decide]** whether touch should keep them
  on every card instead.


## Minimal chrome, History sidebar, shortcuts, passkeys (2026-11-23)

- **[blocked] Passkeys on macOS** (item 101). Still Apple's entitlement
  `com.apple.developer.web-browser.public-key-credential`; not requested yet (owner, 2026-11-23).
  Apple's entitlement page (read 2026-11-23 through its JSON endpoint) lists macOS 13.3 and Mac
  Catalyst only, and the request needs the **Account Holder of an organization** developer account.
  Done in code: `npm run macos:passkeys` (`scripts/macos-passkeys.sh`) builds a bundle signed with
  it once a Developer ID provisioning profile carrying it sits at
  `src-tauri/macos/embedded.provisionprofile`; the ordinary build never has it (a restricted
  entitlement without a matching profile stops the app launching; `config_hardening.rs`). A build
  that has it asks once at launch for the person's permission
  (`ASAuthorizationWebBrowserPublicKeyCredentialManager.requestAuthorizationForPublicKeyCredentials`);
  Settings → General → Passkeys shows whether the build has the entitlement and the permission.
  **[verify]** whether WebKit needs that permission for `WKWebView` at all (Apple documents it for
  browsers that run WebAuthn themselves); asking is harmless if not. **[verify]** that PlistBuddy
  adds the three keys to the entitlements file with its XML comment in place, and that Tauri 2.12
  embeds `bundle.macOS.files` before signing. The profile's application identifier must be
  `<team>.com.laffan.snorkle`; the script stops otherwise.
- **[verify] Passkeys on iPadOS.** An Apple engineer wrote on the developer forums (thread 837755)
  that an iOS browser needs only `com.apple.developer.web-browser` and that `WKWebView` then
  supports passkeys; Apple's page for the macOS entitlement does not list iOS. So item 102 (the
  default-browser grant) is also what passkeys wait for on the iPad. Not tried.
- **[decide] ⌘Q is macOS only** (owner, 2026-11-23). iPadOS has no API for an app to quit; ending
  the process is what Apple's guidance tells apps not to do. Quit is in `SHORTCUTS` but neither
  offered nor reserved on iPadOS (`ShortcutDef::available`), so ⌘Q stays free there and Settings →
  Keyboard does not list it. On macOS the key monitor takes it before a page can, and calls
  `terminate:` as the menu's Quit does (the session is still written in `RunEvent::Exit`).
- **[verify] ⌘⇧R and ⌘⇧H.** New defaults: night vision (⌘⇧R; ⌘R stays Reload) and History
  (⌘⇧H). Safari uses ⌘⇧R for Reader and ⌘⇧H for Home; Snorkle has neither. A user binding that
  already used either combination is refused at launch as a clash and the defaults are restored
  (`applyBindings` falls back to `[]`), which drops the user's other changes too.
- **[decide] ⌘W on a pin's or bookmark's tab** opens a new tab (owner, 2026-11-23). Before, a pin's
  tab showed "Pinned tabs stay open…" and a bookmark's asked whether to remove the bookmark; the
  bookmark is now removed only with its × or ⌘D. The confirmation no longer has a ⌘W variant.
- **[verify] History in the sidebar.** History replaces the sidebar's contents (as Save for Later
  did), not the page: Menu → History or ⌘⇧H, × or Escape to leave; with the sidebar hidden, it is
  shown and hidden again with History. A visit opens in the current tab and History stays open.
  Saved pages are listed first (filtered by the search), then the visits by day (hour headings
  dropped for the narrow column; each row keeps its time). Clearing history keeps them
  (`Store::clear_history` never touched `later/`). The saved page text (the 100 most recent pages)
  is kept, as before, with its size on the row and its dialog (owner, 2026-11-23).
- **[verify] Save for Later from History** (`save_page_for_later`, `saved::save_url`): the page is
  loaded in a hidden tab of the default profile (`Browser::open_in_background`, through the
  navigation policy), then saved as a tab's own button does and the tab closed. The tab shows in
  the sidebar while it loads, and its load adds a visit to history. **Unverified:** whether WebKit
  loads, runs the capture script in and archives a view that was never on screen while its content
  process may be suspended (`inactiveSchedulingPolicy = .suspend`); if not, the item is saved
  without an archive (it opens live), or the 40 s wait ends with "The page didn't load". If that is
  what happens on a device, the fallback is to show the tab for the capture (owner's other option).
- **[decide] No thumbnails** (owner, 2026-11-23). Save for Later no longer snapshots the page;
  saved pages are rows (site letter or bundled icon, title, site, page count). Thumbnails already
  stored stay on disk with their items and are no longer sent to the chrome. The 1.5 s plain
  preview is kept: it makes hidden images and CSS backgrounds load, so the archive holds them.
- **[verify] The window's buttons on hover** (macOS): no title strip any more; the close,
  minimise and zoom buttons are hidden unless the pointer is in the window's top-left 96 × 44 pt
  (`keys::BUTTON_CORNER`, the same mouse monitor as the edge pointer). They then sit over the top
  of the sidebar (pins). A 12 pt strip at the top of the docked sidebar still drags the window
  (double-click zooms); with the sidebar hidden there is no drag area, as before.
- **[verify] No status bar on iPadOS.** tao's root view controller is told
  `setPrefersStatusBarHidden: YES` at launch and whenever the app becomes active
  (`ios::hide_status_bar`), so the chrome's top safe-area inset should become 0. Whether iPadOS 26
  windowing still shows a status bar for a windowed (not full-screen) app is unknown.
- **[decide] What "minimal" removed.** All drop shadows (chrome and notebook; the flyout and narrow
  sidebars get a 1 pt outline instead, popups and the pill keep their 1 pt border); the active tab's
  ring (its background remains); pins' tiles (an icon alone; a dot marks the pin whose tab is
  shown, a background on hover); the empty pins/bookmarks explainer texts (empty lists take no
  room and open up as dashed drop targets while a row is dragged; the bookmarks' end zone has no
  text); the foot's buttons showed only while the sidebar is pointed at or has focus (since 2026-12-31
  they fade to half with the rest instead); the address field's share and copy buttons only while the URL bar is pointed
  at (touch-only: always). Running downloads' dot on the menu button fades with the foot.
- **[verify] One AI button.** The summary and chat buttons are one sparkle button, before the
  Notebook and ⋯ (now last). It opens both, summary above chat, with one close button; pressing it
  summarizes a page with no summary yet, other ways in (Ask AI on a selection, a definition's
  follow-up, ⌘⇧\) leave the summary waiting for its Summarize button. The summary is no longer
  per tab: on another tab the panel asks "Summarize …?" instead of opening only where it was
  turned on. Summarize Again is a circular arrow now (the sparkle is the AI button's).

## Performance batch 1 (2026-11-23)

- **[verify] Masks.** Each page view is masked only with the holes over it (`holes_over`); a slide
  first restores all the old holes, glides, and cuts back when it ends (both platforms). Not run on
  a device: check that the sidebar's slide still moves the cut-outs with it, and Instruments'
  offscreen-rendering count while scrolling with the attached bar (should be none).
- **[verify] Shared process pool.** Apple's headers say `WKProcessPool` "no longer has any effect";
  Search measured 41–59 ms → 9–10 ms to load start with one on macOS 26. Compare `timing: load …
  load started after … ms` with and without.
- **[verify] Memory pressure on macOS.** `DISPATCH_SOURCE_TYPE_MEMORYPRESSURE` on the main queue;
  warning and critical both keep only the shown pages live. Try with Xcode's memory pressure
  simulation (`sudo memory_pressure -l warn`) and watch Menu → Console.
- **[decide] The Mac's budget**: 6 / 12 / 20 / 30 live pages for < 8 / < 16 / < 32 / ≥ 32 GB, 30
  minutes in the background. Search has no count limit at all.
- **[gap] A picture while a dropped page reloads** (as Search shows) is not done: the host would
  keep a snapshot of each page it hides and cover the reloading view with it until the load
  commits.

## Performance batch 2 (2026-11-23)

- **[verify] Ad-hiding now works.** Until now no element was ever hidden: the converter's
  exception for first-party documents (`adblock::content_blocking::ignore_previous_fp_documents`)
  followed the hiding rules in every list, and WebKit takes a page's hiding rules from its document
  load. Hiding now has its own list without that exception (measured in WebKitGTK: 60 of 60
  elements hidden, 0 before). On a device: open a news site with the ad blocker on and off for it.
- **[decide] Generic hiding only in the page, not in its frames** (`load-context: top-frame`):
  a page with 40 frames loaded in 239 ms instead of 1,110 ms (WebKitGTK). Ads inside frames are
  still blocked by the network rules; only the empty boxes they leave in third-party frames show.
- **[decide] What hiding still costs**: about 60 ms more per page load and per full restyle on the
  build machine (less on an M-series Mac), mostly from 572 generic selectors with attribute
  matches. Dropping those would halve the restyle cost and hide fewer ads; not done.
- **[verify] `load-context`** is assumed supported by WebKit on iPadOS 26 and macOS with Safari 26
  (WebKitGTK 2.52 accepts and applies it). A WebKit that rejected it would fail to compile the
  hiding list, and the toast "Ad blocker could not start" would show.
- **[decide] Page text read after 8 s** (was 1.5 s), and only from a page still on screen, done
  loading and on the same address: pages glanced at are no longer in History's text search.
- **[verify] View modes' cost** (black and white, hidden media) is in how WebKit draws the filters
  and was not measured; their scripts already do pointer work once per frame. Compare scrolling and
  Activity Monitor's GPU column with the palette and images buttons on and off.

## Performance batch 3 (2026-11-23)

- **[decide] A floating URL bar without masks** needs a choice between drawing the chrome above
  the pages (transparent web view; cursor and hover from two views) and a second web view for the
  bar (macOS only). Measure first: scroll a long page with the floating pill and with ⋯ → Attach
  URL Bar (no mask at all since batch 1) and compare Activity Monitor's GPU and Energy columns. If
  they are close, keep the pill and its mask.
- **[verify] Notebook on demand.** Its scripts load the first time it is opened or sent something
  (⌥-click, a clip, the copy button with ⌥, a drop on its button); the first send may take a moment
  longer. A notebook left open loads at launch as before.
- **[verify] `progress` events** carry a tab id, whether it is loading and the percentage; the
  chrome updates the bar and its copy of the tab. Anything else that changes during a load still
  sends the whole state.


## Pins keep their page, research sessions, groups, dark favicons (2026-11-24)

- **[decide] What counts as leaving a pin's page.** Any other address once the fragment is set
  aside: a different path *or query*. So a pinned Google Calendar opens a new tab for each week the
  user moves to (its route changes after a click), and a pinned search page for each new search; a
  pinned Gmail does not (its views are fragments). Alternatives: compare origin and path only (query
  changes stay), or same-site navigations stay and only other sites open new tabs.
- **[decide] What stays in the pin.** Form submissions (a sign-in form must post in place; a search
  form also stays), redirects, script navigations without a click (`location = …` from a timer),
  and address changes the page makes on its own after loading. A script navigation started from a
  button's click handler (not a link) *is* followed in place: WebKit's public API does not say
  whether a navigation had a user gesture (`_isUserInitiated` is private), so only links
  (`LinkActivated`) and same-document route changes after a reported click are caught.
- **[verify] The guard's ordering.** A single-page app's route change is caught only if the watcher's
  tap report (posted before the app's own click handler runs) reaches the core before WebKit's KVO
  `URL` change (both come from the same web process, assumed in order), and within 1.5 s. If the URL
  change comes first, the pin follows the route. Also unverified: that `evaluateJavaScript` right
  after `didCommitNavigation` runs in the new document (the guard is set again after
  `didFinishNavigation` in case not), and that `GoBack` makes apps restore their previous view
  (they handle `popstate`); with no back history the pin's page is loaded again.
- **[verify] Stopped clicks.** The watcher stops the click in the capture phase on the window, before
  React's and other routers' listeners on the document or root. A page that registered its own
  window capture listener first still sees the click (and may route); the KVO path then applies.
  Links inside frames are not watched (main frame only).
- **[decide] A bookmark made from a pin** has the pin's address, so it shares the pin's tab (tabs are
  keyed by address): opening the bookmark shows the pin's tab, guarded as a pin's. Separate tabs
  would need item ids instead of addresses as keys.
- **[decide] Research sessions in the start page**: a session's start page lists its own tabs and
  history only, not pins, bookmarks or other sessions' tabs. History, Downloads, Save for Later and
  page chats are shared by all sessions.
- **[decide] Remove** in the tab menu closes the tabs (as the owner's word for the menu item); for
  bookmarks it removes them. Closing a tab group's tabs and removing a bookmark group's bookmarks
  ask first; Remove on chosen rows does not.
- **[decide] ⌘-click on a bookmark** now chooses it (it opened the item menu since 2026-11-09);
  right-click still opens the menu, and ⌘-click on a pin still does. On iPadOS without a keyboard
  there is no way to choose several rows (no long-press choice yet).
- **[verify] ⌘⇧N.** New default for New Private Tab. A user binding that already used it (Settings →
  Keyboard) is refused at launch as a clash, and, as for ⌘⇧R and ⌘⇧H, `applyBindings` then restores
  all defaults.
- **[verify] Dark favicon copies.** The core assumes the platforms draw premultiplied 8-bit pixels
  with alpha in the fourth byte (macOS `NSBitmapImageRep`: RGBA; iPadOS `UIGraphicsImageRenderer`:
  BGRA assumed); the brightness test weighs the first and third channels alike so the order does not
  matter. On iPadOS the icon is drawn twice (the second time turned light before encoding). Not run
  on either platform. The threshold (mean brightness < 0.3, < 10% light) may need tuning against real
  icons (GitHub, X, Notion, Apple). The light chrome has no mirror case (white icons on transparency
  stay as they are).
- **[verify] Notebook per session.** Moving between sessions flushes the notebook shown and loads the
  other's; a save still on its way for a deleted session is refused by the core. Not tried with a
  large notebook (64 MB) or while a clip is being made.
- **[gap] Not done:** moving tab groups as a whole by dragging (only into the bookmarks bar), groups
  in the pinned grid (not wanted), choosing pins, colours for groups, and sending a whole research
  session's tabs back at once (choose them, then Send to).
- **[decide] Export Notebook's format** (2026-11-24): one self-contained HTML page (the canvas as
  drawn: ink, quotes, clips, links, typed notes), which any browser opens and can print to PDF.
  Typed notes are shown as their Markdown text, not rendered (no Markdown renderer runs on export).
  Alternatives: Markdown (text, quotes and links only; ink and clips lost), a PDF or image of the
  canvas, or the raw notebook JSON (lossless, but only Snorkle reads it; there is no import).
- **[decide] A tab dropped on a session's row** adds a link to that session's notebook; the tab
  stayed where it is until 2027-01-01 and is closed since, as when dropped on the notebook shown. Dropping it on the notebook shown places the link where
  it was let go.
- **[verify] Export on a device.** The save panel (macOS) and the Files export picker (iPadOS) are
  the ones Downloads uses, unchanged; the exported page's look was checked only in Chromium.

## Round 3: one AI panel, the quote drag on iPad, ⌥ outline, clip copy (2026-11-24)

- **[verify] The quote drag on iPad** (owner report: two dashed lines in different colours, a
  zooming effect, and the window leaving full screen). Neither line's code changed since the
  notebook was added (f048b94): the chrome draws a red line from the quote button, and the page draws
  its own red line from its right edge (inside the page, so its black-and-white and dark filters
  recolour it). What changed is the window's top: since cfbb949 (2026-11-23) the iPadOS status bar is
  hidden, which put the notebook's bar, and its quote button about 20 pt from the top, inside the
  strip by which iPadOS 26 drags windows (about the top 30 pt, per Apple's developer forums). A drag
  begun there is taken as the system's window drag, which shrinks the window out of full screen
  (the "zoom") while both lines are drawn. Fix: on iPadOS the chrome keeps its top 30 pt clear
  (sidebar rows and right panels start below it). Not run on an iPad. If it persists, the next
  step is native: tao's root view controller can defer top-edge system gestures
  (`setPreferredScreenEdgesDeferringSystemGestures:`), which Apple does not document for window
  dragging; or the status bar could come back.
- **[decide] ⌥-click now clips.** While ⌥ is held the element under the pointer is outlined;
  ⌥-click clips it at once. Before, ⌥-click on text selected its sentence and offered "Send to
  Notebook" (a quote), and on an image offered "Send to Notebook" (a clip). Quotes now come from a
  selection (select, then ⌥-click), the quote button, or text with no outlined element under it.
  The outlined element is the innermost one laid out as a block, at least 16 × 12 and no larger
  than the view; there is no way yet to step out to a larger one (e.g. with the scroll wheel).
- **[decide] One AI panel.** The chat lives under the summary in one scrolling column with its box
  at the bottom. New Chat (+) and Earlier Chats (an icon) moved to the panel's foot, beside the model.
- **[decide] Right panels per session.** Everyday browsing and each research session keep whether
  the AI panel and the Notebook are open (stored per session in the chrome's `localStorage`) and
  whether ⌘⇧\ hid them (until the app quits). A new research session opens with its Notebook and
  without the AI panel.
- **[verify] Copy Picture** uses the Clipboard API (`ClipboardItem` with a PNG promise) from the
  chrome's web view; WebKit should allow it on a press. Checked only in Chromium.

## Round 4: one quote line, bookmarks back to tabs, one New Tab (2026-11-24)

- **[verify] One quote line.** The two lines of round 3 were the chrome's (red, from the quote
  button) and the page's (from the page's right edge at the button's height, so not where the
  chrome's line crossed it; and grey, because the page's black-and-white filter on `<html>`
  recoloured it). The page's segment now starts where the chrome's line crosses the page's right
  edge, and the page draws it and its dot as manual popovers in its top layer, which root filters do
  not reach (checked in Chromium with `html{filter:grayscale(1)}`; WebKit has had popovers since
  Safari 17 and should behave the same). In split view the chrome's line passes under the other half
  without showing there.
- **[decide] The iPad strip in the notebook.** The dark band above the right panels is gone: they
  reach the top of the window. The notebook's bar (when it is the top panel) still keeps its buttons
  below the ~30 pt window-drag strip, filled with the notebook's own background, because a quote
  drag begun in that strip is what took the window out of full screen. Putting the buttons flush at
  the top would bring that back unless a native fix is found (see Round 3). Not run on an iPad.
- **[decide] The quote button while a page loads** is dimmed and says to wait when pressed; a load
  that starts during a drag ends it. A page still loading in the other half of a split is not marked
  either.
- **[decide] Bookmarks dragged into the tab list** are removed as bookmarks (the owner's
  "unbookmark"), not copied. Their tabs keep any page already loaded in them. Pinned items are not
  part of this (they have their own drag into the bookmarks bar).
- **[decide] One New Tab.** An empty New Tab (never loaded, no notice, not a pin's or bookmark's
  tab, not half of a split) closes when another tab is chosen; ⌘T in such a tab of the same profile
  only focuses its field (⌘⇧N in a normal empty tab still opens a private one). Restoring a session
  still adds its start-page tab.
- **[decide] Copy Text dragged out** makes a quote of the clip's whole text (up to 4,000 characters)
  linking the clip's page without a text fragment, since text recognition's words may not match the
  page's text exactly.
- **[decide] Night vision** is now Menu → Turn On/Off Night Vision (and ⌘⇧R, and Settings); the
  sidebar's eye is gone and a book in its place starts a research session.

## The sidebar stayed opaque and in colour (2026-11-24)

- **[verify] Cause not reproduced.** Owner report: after a while the sidebar stopped fading and its
  icons stayed in colour wherever the pointer was. Only `#sidebar:hover`, `#sidebar:focus-within`
  or a drag could do both (the menu, drag and resize rules lost to the fading rule on specificity,
  so they never made the sidebar opaque). WebKit gates `:focus-within` on its view being first
  responder and does not focus buttons on click (checked in its source), so the likelier stuck
  state is `:hover`: WebKit's last known pointer position in the chrome, which it may not update when
  the pointer goes from the sidebar to a page view (on iPadOS hover follows hit testing, so the
  chrome sees no events over pages). Not run on a Mac or iPad. The fade now follows `body.sb-live`,
  cleared by the host's `chrome_pointer(false)` whenever the pointer is over a page or out of the
  window, so it no longer depends on WebKit noticing. The Console notes, once per launch, when
  WebKit still had `:hover` on the sidebar as the host reported the pointer gone ("sidebar: WebKit
  still had the pointer over the sidebar…"): seeing it confirms the cause.
- **[decide] What keeps the sidebar opaque:** the pointer over it, keyboard focus in it
  (`:focus-visible`: a field being typed in, or keyboard navigation), an open sidebar menu (main
  menu, item menu, view-mode menu), a row being dragged, or a resize. The find bar and the URL bar's
  menus no longer count for the sidebar's rows (they never did in practice; they still show the
  foot's buttons, as before).

## The History preview (2026-11-24)

- **[verify] On a device.** The preview page is placed natively over the dialog's body
  (`Pane::Preview`); checked only by type-checking the macOS and iPadOS hosts and with a fake
  backend in Chromium. To check: it lines up with the body (corners included) as the window is
  resized; it scrolls and takes clicks; the dialog's buttons stay clickable (they are not over the
  page). Escape closes it only while the chrome has the keyboard: after a click into the page,
  the page has it and Escape goes to the page (Close and a click beside the dialog still work).
- **[decide] Every visit opens in the dialog,** not only visits with saved text (those used to
  open in the current tab at once). Open Page in the dialog loads the visit in the current tab, as
  before; it does not reuse the preview's loaded page.
- **[decide] A preview is not a visit:** it is not written to history, so a visit does not jump to
  the top of the list when opened in the dialog. Opening it with Open Page records it as usual.
- **[decide] Save for Later closes the dialog** (saving a tab closes the tab; the preview's tab is
  saved the same way). It reads Saved for a page already saved for later.
- **[decide] A page that cannot show** (blocked, offline, another app's address) leaves the saved
  text or "Loading…" in the dialog; Open Page shows the page's notice in the tab.

## History selection, folded days, the new tab page, ⌘W (2026-11-24)

- **[verify] ⌘W on iPad.** Cause found in the code, not reproduced on a device: closing the tab
  whose page had keyboard focus destroyed the view, leaving nothing first responder, and iPadOS
  then delivers no key commands until a tap (as already noted for returning from another app), so
  the next ⌘W did nothing. The host now gives focus to the page in front (or the chrome) after
  such a change. macOS was not affected (its key monitor sees every key).
- **[decide] ⌘W on a pin's or bookmark's tab** still opens a New Tab instead of closing (owner
  decision 2026-11-23). Since a tab dragged into the bookmarks bar or bookmarked with ⌘D becomes
  the bookmark's tab, ⌘W stops closing it from then on, which can read as ⌘W "not always"
  closing. Changing this is one line in `closeTabShortcut` (`ui/chrome/shortcuts.js`).
- **[decide] Restore and Send to** open each selected page once (the newest visit's title), at
  most 100, as tabs that load when chosen. Send to → New Research Session names the session after
  the search (or "New Research", to be renamed) and shows it with its first page, closing History.
- **[decide] Folded days** are remembered until the app quits, not stored; a search starts with
  every day open and its folding lasts for that search only.
- **[decide] No URL bar on an empty tab** also hides the AI and Notebook buttons there (they are in
  the pill); ⌘⇧\ and the notebook's own × still work. A new research session starts on an empty
  tab, so its Notebook (open by default) shows, but the AI panel cannot be opened from the pill
  until a page loads.
- **[verify] Pinterest and Substack icons.** Pinterest's country sites (a list of common ones),
  pin.it links and every *.substack.com publication match; Substack publications on their own
  domains show their favicon as before.
- **[verify] Pins at the top on iPad.** The sidebar no longer leaves the window's top 30 pt empty
  (owner request 2026-11-24), so the first row of pins is back in the strip iPadOS 26 drags windows
  by; a long-press drag of a pin begun there may move the window instead.

## Notebook: ⌘⇧\, the sidebar's colour, one capsule, clip links, back to a clip (2026-11-25)

- **[fixed 2027-01-01: the key is the right sidebar's again, id `toggle_right`] ⌘⇧\ is the Notebook's.** It shows or hides the Notebook as its button does (the
  shortcut's id is now `toggle_notebook`, title "Show or Hide Notebook"). Nothing hides all the
  right panels any more, and the AI panel has no shortcut; the state that kept them hidden is gone.
  A custom binding saved for the old "Toggle Right Panel" no longer applies (its id changed): ⌘⇧\
  is back as the default.
- **[fixed 2026-12-31: Show / Hide Notebook is in the sidebar's ☰ menu, on every tab] No close button in
  the notebook.** Its button in the URL bar and ⌘⇧\ close it. On an
  empty tab the URL bar (with that button) is hidden, so on an iPad without a keyboard the notebook
  cannot be closed there until a page loads (before, its × could). Options: show the Notebook button
  on the start page, or keep a close button only there.
- **[decide] The sidebar's colour.** The notebook is drawn in `--side`, its capsule and menus in
  `--bar`. Chips keep `--bg`, so in the light theme they now sit #f2f2f2 on #eaeaea (they were on
  white): lighter contrast than before.
- **[verify] Links in clips.** A clip keeps the http(s) links whose boxes meet its region, as the
  page lays them out when it is clipped (an image inside a link brings that link). Links within the
  page itself (`#…`, or the page's own address) are left out. Clips made before this have none.
- **[verify] Back to a clip.** A tap on a clip opens its page and scrolls it to where the clip was
  taken, then outlines that box for 2 s. The box is in the window's document coordinates: a page
  that scrolls an inner element instead of the window opens without scrolling, and a page whose
  layout changed since (lazy images, another window width, new content) lands nearby rather than
  exactly. `window.scrollTo` is called from the client world; confirm on WebKit that it scrolls the
  page. A page opened in a new tab is scrolled once it has loaded; the try is dropped after 30 s.
- **[decide] Things from pages stack.** Anything that arrives without a drop point (clips, quotes,
  links, Send Page to Notebook) goes under everything on the pad, in a column, 24 pt apart, and the
  pad glides to it; before, while the notebook was shown, it went to the middle of the view. Clips
  that already overlap in a notebook stay where they are (the lasso or a drag moves them).
- **[verify] Pages added to a closed research session's notebook** (a tab dropped on its row,
  `notebook::add_page` in Rust) still count a clip as 200 pt tall when placing the link under
  everything, so that link can overlap a tall clip's foot. Not changed in this round.

## Share extensions: "Snorkle" in the share sheet (2026-11-25)

Nothing here has been compiled or run: the Swift sources (`src-tauri/share/`) need Xcode, and
this repository is developed on Linux. The Rust side type-checks for both platforms.

- **[verify] Build, iPad.** `npm run tauri ios init` (from the repository root, on a fresh
  `src-tauri/gen/apple`) renders `src-tauri/ios/project.yml` (Tauri 2.12.4's template plus the
  `SnorkleShare` target), then `npm run ios:build`. Check: the target builds and is embedded in
  `Snorkle.app/PlugIns`; automatic signing with a free account registers `com.laffan.snorkle.share`
  and `group.com.laffan.snorkle`; the signed app and extension both carry the group
  (`codesign -d --entitlements - …`). The template path is read relative to where `ios init` runs.
- **[verify] Build, Mac.** `npm run tauri build` runs `scripts/macos-share-extension.sh` (swiftc,
  `-e _NSExtensionMain`, sandbox entitlements, ad hoc or `APPLE_SIGNING_IDENTITY`) and the bundle has
  `Contents/PlugIns/SnorkleShare.appex`; `codesign --verify --deep --strict` passes on the app;
  `pluginkit -m -i com.laffan.snorkle.share` lists it after the app is opened once; it appears under
  System Settings → Login Items & Extensions → Sharing. Whether an ad-hoc-signed extension inside an
  unsigned app is loaded is assumed, not checked.
- **[verify] iPad flow.** From Safari, Notes (text with a link) and a link's share button: Snorkle
  is listed; choosing it says "Sent to Snorkle"; Done, then switching to Snorkle opens the link in
  a new tab once; Open Snorkle switches to Snorkle with the link in a new tab (and not twice). The
  responder-chain open was reported working on iOS 26 and 27 in a developer-forum sample
  (Sept 2026, thread 848791); if it fails, the sheet says so and the link waits.
- **[verify] Mac flow.** Share → Snorkle from Safari and Notes: the link opens in a new tab while
  the other app stays in front (also with Snorkle not running: it launches in the background);
  Open Snorkle brings it forward. `NSWorkspace.open(_:withApplicationAt:)` from the sandboxed
  extension is assumed allowed; it falls back to opening the link by its scheme.
- **[decide] App Review.** Apple says there is no supported way for a share extension to open its
  app (only Today and widget extensions); other browsers use the same responder-chain call. If App
  Review objects, removing Open Snorkle on iPad leaves the supported part: the link waits for the
  next switch to Snorkle.
- **[decide] Shared text.** The extensions are offered for any shared text as well as links (so
  apps that share a link inside text work); for text without a link the sheet says so.
- **[decide] Mac sends at once** (choosing Snorkle in the Share menu opens the tab, without a
  confirm step); the iPad queues at once. Both offer Open Snorkle afterwards.

## ⌥-click straight to the notebook (2026-11-25)

Cause of "most ⌥-clicks add nothing", found by running the watcher in Chromium on kottke.org and
Substack pages: the page heard of ⌥ only from its own key events (which need keyboard focus) or a
pointer move with ⌥ down. An ⌥-click without either was swallowed, and so was a second ⌥-click
without letting ⌥ go; ⌥-click on a link or on text gave a "Send to Notebook" button instead of a
clip. All three are fixed in the watcher and checked there (all three ways of pressing, live on
kottke.org and Substack, and on a local page shaped like nytimes.com's markup, since nytimes.com
refuses automated browsers).

- **[verify] On a Mac and an iPad:** ⌥-click clips at once on kottke.org, a Substack post list and
  nytimes.com, with the page focused and after clicking in the chrome or the notebook first; a
  second ⌥-click while still holding ⌥; the outline shows as soon as ⌥ goes down (macOS: told by the
  app); the clip's links appear under it. WebKit is assumed to give pointer events ⌥ from the
  hardware's state (Chromium does) and to let a pointer capture move to the watcher's cover.
- **[verify] Scrolling with ⌥ held** grows the outline (up) and shrinks it (down), with a mouse
  wheel and a trackpad; the page does not scroll meanwhile. Steps are 40 px of scrolling each.
- **[decide] What ⌥-click takes by default:** the innermost block under the pointer, widened to a
  link that wraps it (NYT story cards come whole); a Substack post's title alone is its own block,
  so the whole preview takes two scroll steps. A different default (e.g. always the nearest card)
  is a rule in `pickAt`.
- **[decide] `notebook_link_title`** (native command, fetches a linked page's title) has no caller
  now that ⌥-click no longer adds bare links; removing it (and `Report::Link`) removes native attack
  surface.
- **[verify] Large clips:** a JPEG over 2 MB is encoded again at 0.6 and 0.4 quality; nothing
  measured on a Retina screen yet.

## Dialogs, fullscreen, media and the Substack pin (2026-11-30)

Checked here: the core's tests (pins, `PauseMedia`, dialog text), clippy `-D warnings` for
`aarch64-apple-ios` and `aarch64-apple-darwin` (no SDK), and the chrome's dialog UI in Chromium with
a stand-in for the app (confirm, prompt with default text, alert, a dialog put back on a tab switch
and shown again with what was typed, Block Dialogs, a dialog the host closed). Not run on Apple
hardware.

- **[verify] Dialogs on a device:** `alert`, `confirm`, `prompt` from a page and from a cross-origin
  frame (the heading names the frame's site); the page waits until answered; Return and Escape with
  a hardware keyboard (on iPadOS the chrome must take the keyboard from the page:
  `focus_chrome`); typing in a prompt on iPad (software keyboard); a dialog while another tab is in
  front appears when that tab is chosen; reloading or going Back with a dialog open answers it
  (WebKit is assumed to wait for the answer before it loads anything else); closing the tab; a
  `beforeunload` prompt is not covered (WebKit asks through a private delegate method, so pages
  leave without it, as before).
- **[decide] Native alerts instead.** The chrome's confirmation keeps the browser's look and its
  hole keeps the page from drawing over it; a `UIAlertController` / `NSAlert` sheet would be
  app-modal (no other tab while it is open) and needs native UI code on each platform.
- **[verify] Element fullscreen on a device:** YouTube's (desktop page) fullscreen button and
  double-click on iPad and Mac; Vimeo; a site's own player; leaving with the system control and with
  Escape; turning the iPad in fullscreen (the page is laid out again for its pane afterwards,
  `fullscreen_ended`); ⌘-shortcuts while in fullscreen (a tab switch ends it). Apple forum reports:
  on iPadOS 18.0–18.2 `requestFullscreen` sometimes failed for elements other than `<video>` (fixed
  in 18.3, FB15553776); on macOS 15.2 a paused fullscreen video disappeared in an app whose web view
  was placed with Auto Layout (the host sets frames, not constraints).
- **[decide] What leaving a tab pauses.** `pauseAllMediaPlayback` pauses audio as well as video, in
  every frame, and a picture in picture too. Pausing video only would need a script in every frame
  of every page (a new injected script, reviewed as C-channels are) and would miss video in closed
  shadow roots. Also open: whether going back to the tab should resume what was paused (WebKit's
  `setAllMediaPlaybackSuspended`, which also blocks playing in the background tab meanwhile).
- **[verify] Substack pin.** Reported: the pin of `substack.com` opened a post read a week before.
  Cause found in the core: opening a pin returns to its tab as it was left, the tab is saved with
  the page it showed, and once a pin's tab was on a post every link there opened a new tab, so it
  could never get back. Fixed by loading the pin's own address when its tab is brought back
  without a web view on another page. How the tab got to the post is not known (before pins kept
  their page on 2026-11-24, or a route the guard missed); a page's own navigation right after a
  click is now caught too. On a device: open the pin after a relaunch; open a post from
  substack.com/home (a new tab; the pin stays); a pinned site that redirects (`substack.com` →
  `/home`) is still restored as it was after the budget discards its tab.

## Selection menu, Research from a selection, long-press on images (2026-12-02)

- **[verify] Right-click selects a sentence.** Checked in Chromium (Playwright) with the watcher's
  constant code only: the sentence is selected, the native menu is cancelled, both handles drag,
  a right-click inside the selection keeps it, links, fields and images keep their own menus.
  Not checked in WebKit: on macOS WebKit selects the word under the pointer *before* it sends
  `contextmenu` (the watcher notes whether the press was inside the selection on `mousedown`, and
  otherwise replaces WebKit's word with the sentence); trackpad two-finger click and ⌃-click on
  Mac; a pointer's secondary click on iPad (WebKit there may show its own menu instead of sending
  `contextmenu`); handles over pages with `transform`ed or `zoom`ed content and in split view;
  Japanese and Chinese sentences (`Intl.Segmenter`).
- **[verify] Copy.** WebKit's `copy:` sent to the tab's web view from the chrome's menu, while the
  chrome holds the keyboard: assumed to copy the page's selection on both platforms (as Edit →
  Copy does); not run.
- **[verify] Long-press lift and drag on iPadOS.** With the touch timer and
  `-webkit-touch-callout: none` gone, a long press on an image should lift it (drag to Photos,
  Notes, Files, or onto the notebook) and show WebKit's image menu, as in Safari. The
  `-webkit-touch-callout: none` / drag link comes from WebKit's bug tracker and Apple's forums,
  not from documentation. Also check that a drag from a page onto the notebook still arrives as a
  clip of the page (the watcher's `dimg` report) rather than as a file.
- **[verify] Pictures dropped from other apps.** Whether WebKit on iPadOS gives the chrome's
  `drop` event a `File` for a photo dragged from Photos (and in which format: HEIC or JPEG); the
  app accepts PNG, JPEG, GIF, WebP, HEIC and AVIF. The sandboxed drawing (`picture.rs`) assumes
  `didFinishNavigation` comes after the picture has loaded and that `afterScreenUpdates` with
  `decoding="sync"` paints it before the snapshot; a blank clip would mean a short delay
  is needed. A very large picture (tens of megapixels) may take a few seconds.
- **[decide] Research searches use Google**, as "Google This" did; the address bar's search is
  DuckDuckGo. The tabs could use the address bar's engine instead, or the model could be given a
  web search tool to pick real pages (its addresses would then need the same checks as any link).
- **[decide] What Research sends.** The selection (≤ 2,000 characters), the page's title and
  address go to the AI service chosen for Research. A session made without an AI service gets one
  search for the selection.
- **[decide] The selection is not put in the session's notebook.** It could start the notebook
  as a quote with a link back to the page.
- **[decide] Menu wording.** The request said "Send to notebook"; the menu says "Send to
  Notebook", as the app's other menu items are capitalised.
- **[gap] Removed:** Ask AI on a selection (the chat is still in the summary panel) and Define on
  a selection (Define on the new-tab page stays).

## Research asks first; a page behind new tabs (2026-12-06)

- **[decide] Page behind new tabs is off by default.** The request asked for a setting that
  defaults to the Public Domain Image Archive's infinite view; read as "the address defaults to
  it", with the option itself off until turned on. Darken images is off by default too. Turning
  either on by default is a one-line change each (`pref('backdrop')` / `pref('backdropDim')` in
  `ui/chrome/backdrop.js`).
- **[decide] Darken images and the app-wide modes.** With Darken images on, the backdrop is not
  put in black and white or dark pages by the app-wide modes, so a picture pointed at shows in
  colour; with it off, the app-wide black and white and dark pages apply to the backdrop as to
  any page. Hide images and video never applies to it (a wall of grey boxes).
- **[verify] On a device.** Nothing has run in WebKit: the backdrop's view in the start page's
  pane with the field cut out of it (holes); dragging to pan the infinite view and the click that
  ends a drag (the site cancels it; the app does not use the pin guard, which would take it); a
  tap on a picture opening its page in the start page's tab; iPadOS's tap-to-focus on the
  backdrop's container (refused by the core: it is never made active); keyboard focus moving from
  the field to the page when the page is clicked. On iPad there is no hover without a pointer, so
  Darken images leaves pictures dark until tapped (which also opens them). Checked here: the core
  (`browser_backdrop.rs`), the style's presence, and the chrome's holes in Chromium with a
  stubbed bridge.
- **[gap] Memory.** While hidden the backdrop is one more live web view under the live-view
  budget (on a 2-view iPad it competes with the last tab used); it is discarded like any
  background tab and loaded again for the next start page.
- **[verify] Research's question.** The confirmation's field asks for the keyboard with
  `focus_chrome` as the start page's does, after the selection menu took the selection; on iPad
  the page's selection may be cleared when the chrome takes focus (the text was already read).

## Back list, notebook count, iPad window controls, focus mode (2026-12-08)

- **[verify] iPad window controls.** iPadOS 26 does not let an app hide the close, minimise and
  tile buttons of a windowed scene (Apple's forums; `UISceneWindowingControlStyle` only changes
  their style). The sidebar now starts below the area `edgeInsetsForLayoutRegion:` reports for
  them (vertical corner adaptation, less the plain safe area). Not run on an iPad: whether the
  inset is non-zero in a window and 0 in full screen, whether it updates on resize (the chrome
  measures again on `resize` and on return to the foreground, not on every scene change), and
  whether the forum-reported bug where the layout guide stays inset in full screen affects it. If
  the measure comes back 0 in a window, a fixed offset for `html.ipados` is the fallback.
- **[verify] WebKit back list by `msg_send!`.** `backForwardList`, `backList`, `itemAtIndex:` and
  `goToBackForwardListItem:` are called without a binding crate's types; checked by clippy only.
  Whether going back several steps to a page WebKit has evicted from its page cache reloads it as
  a normal back navigation (it should, through `decidePolicyForNavigationAction`).
- **[verify] Focus timer while suspended.** The end is wall-clock time and the watcher thread
  checks it at most every 15 s; on iPadOS the thread does not run while the app is suspended, so
  focus ends at the next check after the app returns (or the next block-list change), and blocked
  tabs' notices clear then.
- **[decide] Back list source.** The list is the tab's own back list (as in Safari and Chrome),
  not the app's history across tabs.
- **[decide] Passage for focus mode.** Ending focus mode early, and changing or removing a focus
  pattern while it is on, need the same passage as the main list; while focus is off, focus
  patterns change without it. Shortening a running focus period is refused; extending it is not.
- **[decide] Notebook count** (in the ☰ menu's item since 2026-12-31, never red). Counts chips (links, quotes, clips, typed notes); hidden at 0; red
  from 11 ("more than 10").


## Notebook: zoom, list; minimap and scroll link removed (2026-12-09)

Checked in Chromium (Playwright) against a stub of the app; nothing run on an iPad or a Mac.

- **[verify] Trackpad pinch in WKWebView.** The notebook listens to WebKit's `gesturechange` and to
  wheel events with `ctrlKey` (reports differ on which current Safari sends; a 2024 report says
  Safari 18 sends the wheel). Once a gesture event is heard, `ctrlKey` wheels are ignored, so a
  WebKit that sends both zooms once per pinch, but the very first pinch of a session could zoom
  twice if its wheels arrive before `gesturestart`. Not checked: whether the chrome's WKWebView on
  macOS delivers either while its own magnification is off, and whether ⌃-scroll with a mouse
  (also a `ctrlKey` wheel) should zoom (it does now, until a gesture is heard).
- **[verify] Finger pinch on iPadOS.** Pointer events for two touches; the gesture events iPadOS
  also sends are ignored while fingers are down. A second finger arriving after the first has been
  held still for 0.5 s finds a lasso already begun (as before) and does not pinch.
- **[decide] Zoom range and reset.** 25 %–400 %, kept per notebook (`pan.z`); a label shows the
  zoom when it is not 100 % and a press on it resets it. No keyboard shortcut (⌘+ / ⌘− stay the
  page's).
- **[decide] What the list shows and where a press goes.** Chips only (links, quotes, clips, typed
  notes), as the button's count; handwriting is not listed. A press opens the item's page; only a
  typed note with no page is shown on the pad. The list does not follow the search field.
- **[fixed] Taps on handwriting threw.** `touches` (notebook/base.js) called `strokeBox` from
  ink.js's closure, out of its scope; a tap or double tap on a pad with
  strokes, and the eraser, threw a ReferenceError (going to a note's page, typing a note by double
  tap). It now takes it from `SnorkleNb`.

## List thumbnails and headlines, native copy, focus-blocked items (2026-12-09, second round)

- **[verify] Native copy.** `copy_text` writes plain text with `NSPasteboard`
  `setString:forType:` (`public.utf8-plain-text`) and `UIPasteboard` `setString:`. Type-checked
  only. The owner reported that the item menu's Copy URL did nothing; the cause was not reproduced
  (assumed: WebKit refusing `navigator.clipboard.writeText` in the chrome's web view).
- **[verify] Selection menu's Copy.** The menu over selected page text still uses WebKit's own
  `copy:` (`copy_selection`), unchanged this round. If that is the Copy that fails, the fix is to
  copy the text read for the menu (C20, at most 2,000 characters) with `copy_text` instead.
- **[decide] Where a clip's row goes.** When a clip's headline is one of its links' words, the
  list opens that link (the story) instead of the page the clip was made on (the feed). The clip's
  chip on the pad still goes back to where it was clipped.
- **[decide] The headline rule.** The block of text set in the largest type in the clipped
  region (bold ×1.1, inside h1–h3 ×1.2; at least 8 characters; first of equals). Clips made before
  2026-12-09 have none and use their links' words or text lines (15 characters, 3 words). Checked
  on a synthetic feed card in Chromium, not on Substack itself.
- **[decide] Focus-blocked items.** Only focus mode greys out pins and bookmarks; ones blocked by
  the main list stay as they were (they open the block page).

## PDF overlays, research menu circle, attached bar ground (2026-12-10)

- **[verify] PDF detection.** Type-checked only. A PDF is recognised from the main frame's
  response MIME type (`application/pdf`); one served as `application/octet-stream` with a `.pdf`
  name becomes a download as before and gets no overlay. After a back/forward cache load the tab
  goes by the addresses it has seen as PDFs (16 per tab).
- **[verify] Download fetches again.** `download_page` asks WebKit to request the PDF's address
  again (with the page's cookies), rather than writing the copy already shown. A PDF that was the
  answer to a form post, or that changes per request, may differ or fail.
- **[decide] Share sends the address.** Share puts the PDF's URL on the share sheet, like the
  pill's share button, not the file. Sharing the file would mean downloading it first (as the
  image menu does through a temporary file).
- **[decide] Which pane.** In split view only the focused pane's PDF has the overlay.
- The ≡ on a research session's row: its round hover mark was fixed at 3 pt from the button's
  left edge (`.row-actions > button::before`) while the button is 40 pt wide there, so the mark
  sat 6 pt left of the icon. Row actions now centre the mark on the button; the row ≡'s extra
  rounded-rectangle hover background was removed. Checked in Chromium.
- The attached URL bar no longer has its own background or top edge: the window's ground shows
  through around the page.

## Notebook in the sidebar, menus, dark pages, new-tab field (2026-12-31)

Nothing in this round was run on Apple hardware. The chrome's UI was run in Chromium with a mocked
Tauri bridge (light, dark, iPad, narrow window), the page scripts in Chromium against synthetic
pages; the native code was type-checked and linted for both platforms.

- **[verify] The system's light or dark reaches pages.** Content views have no appearance of their
  own now, and the browser's colours are set on the chrome's web view only. Check with the system
  light and the browser dark, and the other way round: `prefers-color-scheme` in a page is the
  system's, and changes in an open page when the system's does. Assumed: WebKit fires the
  `MediaQueryList` change event then; `overrideUserInterfaceStyle = .unspecified` /
  `appearance = nil` undo an earlier override on a live view.
- **[verify] The opaque canvas.** With no mode on, a content view is opaque (iPadOS) and its colour past
  the page's edges is WebKit's. A page with no background should be white with the system dark, as in
  Safari, and one with `color-scheme: dark` dark. Look for a flash of white before a dark site paints.
- **[decide] Dark pages with the system light.** The mode is a layer: a site with a dark theme of its
  own still hears "light", shows its light theme, and is inverted like any other. Before, the mode
  asked such sites for their own dark theme, which looks better but is the conflation the owner asked
  to end. With the system dark they show their own theme and only their images are dimmed.
- **[decide] Save for Later's thumbnails and archives** follow the system's setting too (they were
  always light).
- **[verify] Typing on a new tab.** The causes are described in ARCHITECTURE §5b, found by reading and in
  the mock; the owner's own cases were not reproduced on a device. Try: ⌘T while a page is being typed
  in; ⌘T with the page behind new tabs on; closing Settings over a new tab; switching apps and back; a
  hardware keyboard on iPadOS. If a key is still lost, Settings → Console with Record on shows whether
  `focus_chrome` answered false.
- **[verify] ⇧⌥ in pages.** ⇧⌥-click extends a selection in some editors, and in WebKit's own text;
  the cover takes the press first. ⇧⌥ with an arrow key drops the cover until the keys are let go.
- **[verify] Where Vision says the words are.** `boundingBoxForRange:error:` is documented to give the
  box of a range of a recognized line, normalised with its origin at the lower left; for the accurate
  recogniser it may be the box of the word or only of a part of the line. If marks in pictures sit
  wrong, look at `Word::from_fractions` and `ocr::line_words`. Old clips are read the first time a
  search finds them, which takes a moment for each.
- **[decide] Sorting by itself is on** once an AI service is connected, since the request was that AI
  *keeps* the canvas arranged. It sends titles, sites and first words of older items to that service
  once a day, says what it did in a toast, and Undo puts everything back. It is turned off in the Sort
  button's menu. The first time, it waits until there are four older items.
- **[decide] What "added that day" means.** The local calendar day in which the item was made. An item
  put into a column by hand is left there. Items dragged out of every column are sorted again the
  next day.
- **[decide] The same column names** are used as long as something fits; the service may add new ones,
  and an emptied column goes. Nothing merges two columns that have grown alike: Sort Everything makes
  them anew.
- **[gap] Handwriting** is sorted by the page it was written beside, since it is not read; a loose
  stroke with no page goes where the service puts "handwriting", usually Other.
- **[decide] The notebook in narrow windows** (under 700 pt) always has the whole window, as there is no
  docked sidebar to share.
- **[decide] The menu's border.** On 2026-12-09 the item menu lost its border on request. The new menu
  reaches over pages of any colour, so it has a hairline one again.
- **[decide] No Notebook button in the URL bar** (owner request, 2026-12-31). The ☰ menu's Show / Hide
  Notebook replaces it (⌘⇧\ did too until 2027-01-01), and the item count is in that menu item, so it is not in view all the
  time as it was. With the sidebar hidden there is nothing to rest a drag on to open the notebook.
- **[verify] Menus on a device:** touch and hold on tabs, pins and bookmarks (450 ms), that WebKit's own
  callout does not show too, `AccentColor` in the chrome's web view (else the fallback blue), and the
  keyboard's return to the page after Escape.
- **[verify] The sidebar's buttons on hover** (owner report, 2026-12-31). Not reproduced: in Chromium and
  WebKitGTK the chrome's own events alone show them everywhere on the sidebar. What the code did allow
  is a host's "not over the chrome" arriving after the pointer was back, or while it rested there (a click may end
  iPadOS's hovering), with nothing to undo it until the next move. Now the host reports the sidebar
  itself, both ways. Check on the iPad with a trackpad: enter from the page and stop at once; click a
  tab and hold still; rest on the notebook. If the Console says "sidebar: the pointer is over it and the
  web view was not told", the web view was missing moves.
- **[fixed] The notebook's tools** are away until the pencil is pressed (owner request, 2026-12-31), then as
  last left, in the full window too. Undo is among them: with them away it is ⌘Z only.
- **[fixed] The clip outline was grey in black and white** (owner report, 2026-12-31), and in the app's
  dark mode with it: it was inside the page's filtered root. It is in the top layer now.
- **[verify] AI help in Site Scripts on a device:** the replies of a real model in the new form (`code` or
  null, and `note`), which were only checked against made-up ones, the keyboard over the panel on iPad, and
  the page reader in WKWebView (it was run in WebKitGTK and Chromium).
- **[verify] The estimate for Claude.** Its tokenizers are not public and no key was at hand, so the factors
  over OpenAI's count (1.6 from 4.7 on, 1.25 before) are from published comparisons on other text, not
  from pages. The tokens a reply reports are shown under its note: compare the two on a few pages and
  correct `estimate_tokens`. Thinking counts as output and varies most.
- **[decide] What the page leaves out.** Values typed in forms, editors' contents, address queries and
  token-like values are not sent, though "full page" could be read to include them; they say little about
  the markup. Visible text all goes, on signed-in sites too.
- **[gap] Pages larger than a model's window** are not recognized before sending; the provider refuses the
  request and its message is shown. The app doesn't know the models' windows.
- **[gap] Follow-ups send the page again** at full price, after the question; prompt caching is not used.
- **[fixed] Save for Later's own capture did not run from 2026-11-23 to 2026-12-31.** The split of
  `later/capture.rs` had put `pub(super)` into its JavaScript, a syntax error, so only WebKit's copy of a
  page was kept, shown with JavaScript off. The scripts are again as before the split, and
  `crates/snorkle-core/tests/page_scripts.rs` parses every script the app runs in pages (with node; without it,
  only Rust's words are looked for). Pages saved in between stay as they were saved: save them again to
  have the full copy.
- **[verify] Save for Later on a device**, as it has not run there for weeks: a saved page opens offline with
  its scripts and pictures. The capture was run in WebKitGTK and Chromium, not in WKWebView.
- **[fixed] Pictures jumped when pointed at in the app's dark mode** (owner report, 2026-12-31): on light pages,
  and on all pages with images hidden, the resting and the shown filter had different functions, which
  CSS cannot blend. They fade over 0.5 s both ways now. In the same change pictures no longer start as their
  negative when a light page loads or its theme changes (they faded there from no filter).
- **[verify] That fade on a device,** on video too: WebKit draws a playing video in a layer of its own.
- **[decide] Darken images** (the page behind new tabs) fades over 0.35 s and hidden images outside dark mode
  over 0.3 s, as before; only dark mode's was asked for.

## Notebook clips and dragging (2027-01-01)

- **[fixed] Clipping in dark mode flashed the page white** (owner report): a still of the page covers it
  while it is drawn without its view modes. **[verify]** on an iPad and a Mac: no flash at either end, in
  black and white too; that a playing video under the still does not jump; with night vision on a Mac the
  page goes black for about a second instead.
- **[gap] Save for Later shows the page plain in the same way** before it takes its picture, so dark mode
  can flash there too. Not asked for, left as it is; the same cover would do.
- **[verify] Permalinks on real sites.** The rules were written from what sites are known to mark up
  (times that link, `rel=bookmark`, permalink attributes, card headings) and run on made-up pages, not on
  the sites themselves, most of which need an account. What to look at: a post clipped from a feed opens
  that post; a reply clipped inside a thread opens the reply; a story card opens its story.
- **[gap] Items with no link of their own** (some apps open posts with scripts only) keep the feed's
  address. Going back then finds the post only if the feed still shows it near where it opens: the page is
  not scrolled to load more of it.
- **[decide] Clips made before today** keep the address they have. Their words are looked for first, then
  the old spot is shown, with a message.
- **[decide] Quotes** still link to the page shown with a text fragment; they get no permalink.
- **[decide] What counts as only text.** Pictures up to 64 px do not count, so a post with a small avatar has
  its text shown; one with a photo or a link preview does not. The clip's menu shows or hides it.
- **[decide] Dragging out of the notebook** moves plain links and copies from clips and quotes, which hold
  more than the address. The new tabs wait unloaded until chosen, as bookmarks dragged there do.
- **[verify] Dragging between the two with a finger on an iPad.** Run with a mouse in Chromium and
  WebKitGTK only.

## Notebook scrolling (2027-01-01)

- **[verify] The feel, beside the tabs' list, on an iPad and a Mac.** Run in Chromium and WebKitGTK with
  made-up wheel events shaped as each system's. What to look at: a trackpad scroll on an iPad goes on with
  no halt as the fingers lift; on a Mac it does not go on twice; the bounce at the top and the foot.
- **[gap] Resting two fingers on an iPad's trackpad** does not stop the pad while it goes on by itself, as
  it stops the tabs: WebKit tells pages nothing of it. A press, a touch or the next scroll stops it.
- **[gap] 60 frames a second.** WebKit draws a page's own animations at about 60 a second, system scrollers
  at up to 120 on a ProMotion screen, so the tabs can look smoother there.
- **[fixed 2027-01-01, owner's answer: "swipe to scroll, hold to move"] A finger on a clip** moved the clip at
  once; only bare pad (and pinned clips) scrolled by finger.
- **[verify] Swipe and hold on an iPad.** Run with real touch events in Chromium and made-up ones in
  WebKitGTK. What to look at: whether 280 ms to lift an item feels as the tabs do, and that WebKit's own
  callout or a text selection does not start under the hold.
- **[fixed 2027-01-01, owner request: "more like a list than a canvas"] Items in the sidebar** lay wherever they
  were let go, and a deleted one left a gap. Now a list there: one left edge, one gap, dragged into order.
- **[decide] A pad laid out freely in the full window** is lined up by the first change made to it in the
  sidebar (one Undo takes it back; what was side by side stays so). The two views share one set of places. The
  other way would be to keep a second set for the sidebar.
- **[verify] Dragging in the list on an iPad.** Run with real touch events in Chromium and made-up pointer
  events in WebKitGTK. What to look at: that the rows slide smoothly with many clips, and the speed at which
  the list scrolls under an item held at its foot.
- **[fixed 2027-01-01, owner report: "it leaves the notebook, but no new tab is created"] Links dragged into the
  tab list.** Three faults were found. The tab was made, but the list went back to the selected tab at every
  change, so in a long list the new one was out of sight; a drop between two rows put it at the very end; and a
  link whose tab could not be made left the notebook all the same. Run in the real app on Linux, WebKitGTK and
  Chromium. **[verify]** that it is what was seen: no case was found there in which an ordinary link got no tab.
- **[decide] The Notebook has no shortcut.** ⌘⇧\ went back to the right sidebar (owner request 2027-01-01),
  which leaves the ☰ menu. A shortcut needs a key of its own in Settings → Keyboard; none was chosen.
- **[decide] ⌘⇧\ under the expanded notebook** does nothing: the right sidebar is behind it. It could put the
  notebook back in the sidebar and show the panel. In narrow windows the panel opens over the notebook.
