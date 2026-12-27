//! The invitation page for Windows, fitted to the browser it is read in.
//! Every browser words its warning about an unknown program differently, and
//! some may not warn at all, so each gets its own steps. What a browser or
//! Windows shows is always described with "may": nobody here can promise it.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Browser {
    Edge,
    Chrome,
    Firefox,
    Other,
}

impl Browser {
    pub fn name(self) -> &'static str {
        match self {
            Browser::Edge => "edge",
            Browser::Chrome => "chrome",
            Browser::Firefox => "firefox",
            Browser::Other => "other",
        }
    }
    fn named(s: &str) -> Option<Browser> {
        [Browser::Edge, Browser::Chrome, Browser::Firefox, Browser::Other].into_iter().find(|b| b.name() == s)
    }
}

/// Which steps to show. What the person picked on the page wins; otherwise
/// the browser says who it is. `ua_lower` is the user agent in small letters.
pub fn browser(ua_lower: &str, pick: Option<&str>) -> Browser {
    if let Some(b) = pick.and_then(Browser::named) {
        return b;
    }
    let has = |all: &[&str]| all.iter().any(|x| ua_lower.contains(x));
    // Edge and the others built on Chrome all say "chrome/" as well, so they come first.
    if has(&["edg/", "edga/", "edgios/", " edge/"]) {
        Browser::Edge
    } else if has(&["firefox/", "fxios/"]) {
        Browser::Firefox
    } else if has(&["opr/", "opera", "samsungbrowser", "yabrowser", "vivaldi", "duckduckgo"]) {
        Browser::Other
    } else if has(&["chrome/", "chromium/", "crios/"]) {
        Browser::Chrome
    } else {
        Browser::Other
    }
}

/// A Mac, a Chromebook or an iPad that pretends to be a Mac: the app does not
/// run there. Not a bare "cros", which is inside "microsoft".
pub fn other_device(ua_lower: &str) -> bool {
    ua_lower.contains("macintosh") || ua_lower.contains("; cros ") || ua_lower.contains("(x11; cros")
}

/// The four numbered steps for Windows. `get` is the download link; `org` and
/// `contact` arrive escaped.
pub fn windows_steps(b: Browser, get: &str, org: &str, contact: &str) -> String {
    let download = match b {
        Browser::Edge => "<li><p>Edge may say that the file could harm your device. It says so about any program it does not know. Choose <b>Keep</b>.</p>\
<div class='pic dl' role=img aria-label='What the warning in Edge may look like. The button to press is Keep.'><span>Family archive setup (…).exe could harm your device. Do you want to keep it anyway?</span><span><span class=r>Keep</span> &nbsp; Delete</span></div>\
<p><small>No Keep button? Click the three dots beside the file and choose <b>Keep</b>. If Edge asks once more, choose <b>Show more</b>, then <b>Keep anyway</b>.</small></p>",
        Browser::Chrome => "<li><p>Chrome usually just downloads the file. If it says the download is blocked, click the warning and choose <b>Download suspicious file</b> (or <b>Download unverified file</b>).</p>\
<div class='pic dl' role=img aria-label='What the warning in Chrome may look like. The button to press is Download suspicious file.'><span><b>Suspicious download blocked</b><br>This file isn't commonly downloaded and it may be dangerous</span><span><span class=r>Download suspicious file</span> &nbsp; Delete from history</span></div>",
        Browser::Firefox => "<li><p>Firefox usually just downloads the file. If it says <b>This file is not commonly downloaded</b>, click that line and choose <b>Allow download</b>, not Remove file.</p>\
<div class='pic dl' role=img aria-label='What the warning in Firefox may look like. The button to press is Allow download.'><span>This file is not commonly downloaded.</span><span><span class=r>Allow download</span> &nbsp; Remove file</span></div>",
        Browser::Other => "<li><p>Your browser may warn that the file is not often downloaded, or that it could harm your computer. Browsers say so about any program they do not know. Choose to keep the file.</p>\
<p><small>No such button? Look for three dots or a small arrow beside the file.</small></p>",
    };
    let open = match b {
        Browser::Edge => "<li><p>Click <b>Open file</b>, under the file's name.</p><p><small>Gone? Click the small arrow pointing down, at the top right of Edge.</small></p>",
        Browser::Chrome => "<li><p>Open the file: click its name in Chrome's list of downloads.</p>",
        Browser::Firefox => "<li><p>Open the file: click its name in Firefox's list of downloads.</p>",
        Browser::Other => "<li><p>Open the file.</p><p><small>It is in your Downloads folder. Its name begins with \"Family archive setup\".</small></p>",
    };
    let refused = if contact.is_empty() { format!("Tell {org}.") } else { contact.to_string() };
    format!(
        "<li><a class=b href='{get}'>Get the app for Windows</a>{download}{open}\
<li><p>Windows may show a blue box. Click <b>More info</b>, then <b>Run anyway</b>.</p>\
<div class='pic blue' role=img aria-label='What the blue box from Windows may look like. First press More info, then Run anyway.'><b>Windows protected your PC</b><span><span class=r>More info</span></span><span class=e><span class=r>Run anyway</span> &nbsp; Don't run</span></div>\
<p><small>No More info? Click <b>Run</b>. Windows shows this for any program it has not seen often. This one was made for our family. Do this only for this file.</small></p>\
<p><small>If Windows refuses the program and offers no way to run it, stop there. Some Windows 11 computers do not allow programs like this one yet. {refused}</small></p>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: &str = "mozilla/5.0 (windows nt 10.0; win64; x64) applewebkit/537.36 (khtml, like gecko)";

    #[test]
    fn browsers_are_told_apart() {
        let ua = |rest: &str| format!("{WIN} {rest}");
        assert_eq!(browser(&ua("chrome/142.0.0.0 safari/537.36 edg/142.0.0.0"), None), Browser::Edge);
        assert_eq!(browser(&ua("chrome/142.0.0.0 safari/537.36"), None), Browser::Chrome);
        assert_eq!(browser("mozilla/5.0 (windows nt 10.0; win64; x64; rv:145.0) gecko/20100101 firefox/145.0", None), Browser::Firefox);
        assert_eq!(browser(&ua("chrome/142.0.0.0 safari/537.36 opr/125.0.0.0"), None), Browser::Other);
        assert_eq!(browser(&ua("chrome/142.0.0.0 safari/537.36 vivaldi/7.6"), None), Browser::Other);
        assert_eq!(browser("", None), Browser::Other);
        // what the person picked wins, but only one of the four names
        assert_eq!(browser(&ua("chrome/142.0.0.0 safari/537.36"), Some("firefox")), Browser::Firefox);
        assert_eq!(browser(&ua("chrome/142.0.0.0 safari/537.36"), Some("other")), Browser::Other);
        assert_eq!(browser(&ua("chrome/142.0.0.0 safari/537.36"), Some("netscape")), Browser::Chrome);
    }

    #[test]
    fn only_devices_the_app_cannot_run_on_are_sent_elsewhere() {
        assert!(other_device("mozilla/5.0 (macintosh; intel mac os x 10_15_7) applewebkit/605.1.15"));
        assert!(other_device("mozilla/5.0 (x11; cros x86_64 14541.0.0) applewebkit/537.36"));
        assert!(!other_device(&format!("{WIN} microsoft outlook 16.0")));
        assert!(!other_device("mozilla/5.0 (x11; linux x86_64; rv:145.0) gecko/20100101 firefox/145.0"));
    }

    #[test]
    fn the_steps_are_four_and_every_picture_has_a_label() {
        for b in [Browser::Edge, Browser::Chrome, Browser::Firefox, Browser::Other] {
            let s = windows_steps(b, "/get/a-b-c-d/windows", "Mike", "");
            assert_eq!(s.matches("<li>").count(), 4, "{b:?}");
            assert!(s.starts_with("<li><a class=b href='/get/a-b-c-d/windows'>Get the app for Windows</a>"), "{b:?}");
            assert_eq!(s.matches("class='pic").count(), s.matches("role=img aria-label='").count(), "{b:?}");
            assert!(s.ends_with("Tell Mike.</small></p>"), "{b:?}");
            assert!(windows_steps(b, "/x", "Mike", "Call Mike on 01632 960123.").ends_with("yet. Call Mike on 01632 960123.</small></p>"));
        }
    }
}
