//! What the player says about itself, and where problems are reported.
//!
//! A report opens GitHub's new-issue form in the browser, filled in with the
//! build, the system and the adapter. The user reads and submits it there;
//! game titles and home folders are left for the user to add.

const REPOSITORY: &str = "https://github.com/xmoezzz/CrySirror";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Short hash of the commit it was built from; empty outside a checkout.
#[cfg(target_os = "macos")]
const COMMIT: &str = env!("CRYSIRROR_COMMIT");

fn encoded(text: &str) -> String {
    text.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte.into());
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
        out
    })
}

/// Error text without the user's home folder, short enough for a link.
fn shareable(error: &str, home: Option<&str>) -> String {
    let text = match home.filter(|home| home.len() > 1) {
        Some(home) => error.replace(home, "~"),
        None => error.to_owned(),
    };
    text.chars().take(400).collect()
}

fn issue_url(engine: &str, error: Option<&str>) -> String {
    let mut body = format!(
        "**Game (title and edition):** \n**What happened:** \n**How to reproduce:** \n\n\
         CrySirror {VERSION}, {} {}, engine: {engine}\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    let mut title = format!("[{engine}] ");
    if let Some(error) = error {
        title.extend(error.lines().next().unwrap_or_default().chars().take(100));
        body.push_str(&format!("\n```\n{error}\n```\n"));
    }
    format!(
        "{REPOSITORY}/issues/new?title={}&body={}",
        encoded(&title),
        encoded(&body)
    )
}

/// The game window is gone after a fatal error, so the terminal has the link.
pub fn print_report_link(engine: &str, error: &anyhow::Error) {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"));
    let error = shareable(&format!("{error:#}"), home.ok().as_deref());
    eprintln!("Report this problem: {}", issue_url(engine, Some(&error)));
}

#[cfg(target_os = "macos")]
pub use macos::{open_repository, report, reveal, show};

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use objc2::{AnyThread, MainThreadMarker, rc::Retained, runtime::AnyObject};
    use objc2_app_kit::{
        NSAboutPanelOptionApplicationIcon, NSAboutPanelOptionApplicationName,
        NSAboutPanelOptionApplicationVersion, NSAboutPanelOptionCredits, NSAboutPanelOptionVersion, NSApplication, NSColor, NSFont,
        NSFontAttributeName, NSForegroundColorAttributeName, NSImage, NSImageView, NSLinkAttributeName,
        NSMutableParagraphStyle, NSPanel, NSParagraphStyleAttributeName, NSTextAlignment, NSView,
        NSWorkspace,
    };
    use objc2_foundation::{
        NSArray, NSDictionary, NSMutableAttributedString, NSNumber, NSRange, NSString,
        NSValue, ns_string,
    };
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_quartz_core::{
        CAGradientLayer, CAKeyframeAnimation, CALayer, CAMediaTiming, kCAGradientLayerRadial,
    };

    fn open(args: &[&std::ffi::OsStr]) {
        match std::process::Command::new("/usr/bin/open").args(args).spawn() {
            // `open` returns at once; waiting for it leaves no zombie behind.
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(error) => log::warn!("open: {error}"),
        }
    }

    pub fn open_repository() {
        open(&[REPOSITORY.as_ref()]);
    }

    pub fn report(engine: &str) {
        open(&[issue_url(engine, None).as_ref()]);
    }

    /// Shows a folder in the Finder, or a file selected in its folder.
    pub fn reveal(path: &std::path::Path) {
        if path.is_dir() {
            open(&[path.as_ref()]);
        } else {
            open(&["-R".as_ref(), path.as_ref()]);
        }
    }

    fn image_view(view: &NSView) -> Option<Retained<NSImageView>> {
        view.subviews().iter().find_map(|child| {
            image_view(&child).or_else(|| child.downcast::<NSImageView>().ok())
        })
    }

    /// Where the icon's bright glass meets the dark, left to right: two cubic
    /// curves of `icon/crysirror.svg`, on its canvas of 1024 with y down.
    const EDGE: [[[f64; 2]; 4]; 2] = [
        [[131.0, 526.0], [284.0, 563.0], [467.0, 544.0], [612.0, 502.0]],
        [[612.0, 502.0], [752.0, 461.0], [900.0, 392.0], [1000.0, 300.0]],
    ];

    /// Point and direction on `EDGE`, for 0 to 1.
    fn edge(at: f64) -> ([f64; 2], [f64; 2]) {
        let at = at.clamp(0.0, 1.0) * 2.0;
        let part = usize::from(at >= 1.0);
        let (p, t) = (EDGE[part], at - part as f64);
        let u = 1.0 - t;
        let axis = |i: usize| {
            let [a, b, c, d] = p.map(|point| point[i]);
            let value = u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
            let slope = u * u * (b - a) + 2.0 * u * t * (c - b) + t * t * (d - c);
            (value, slope)
        };
        let ((x, dx), (y, dy)) = (axis(0), axis(1));
        ([x, y], [dx, dy])
    }

    /// A soft white spot, brightest in its middle.
    #[allow(unsafe_code)]
    fn spot(size: [f64; 2], centre: [f64; 2], strength: f64) -> Retained<CAGradientLayer> {
        let light = CAGradientLayer::new();
        light.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(size[0], size[1])));
        light.setPosition(CGPoint::new(centre[0], centre[1]));
        light.setStartPoint(CGPoint::new(0.5, 0.5));
        light.setEndPoint(CGPoint::new(1.0, 1.0));
        let colours = [1.0, 0.45, 0.0].map(|alpha| {
            NSColor::colorWithSRGBRed_green_blue_alpha(1.0, 1.0, 1.0, alpha * strength).CGColor()
        });
        let colours: Vec<&AnyObject> = colours.iter().map(|c| (**c).as_ref()).collect();
        // SAFETY: a gradient takes CGColor objects, and the type is a constant.
        unsafe {
            light.setType(kCAGradientLayerRadial);
            light.setColors(Some(&NSArray::from_slice(&colours)));
        }
        light
    }

    /// Runs a highlight along the edge of the icon's bright glass every few
    /// seconds, unless the system asks for less motion. The panel's layout is
    /// private: without an image view the icon stays still.
    #[allow(unsafe_code)]
    fn shine(app: &NSApplication, image: &NSImage) {
        const SECONDS: f64 = 3.6;
        /// The part of a cycle in which the highlight is under way.
        const TRAVEL: f64 = 0.42;
        const STEPS: usize = 48;
        if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
            return;
        }
        let Some(icon) = app.windows().iter().find_map(|window| {
            let panel = window.downcast::<NSPanel>().ok()?;
            panel.isVisible().then(|| image_view(&*panel.contentView()?)).flatten()
        }) else {
            return;
        };
        icon.setWantsLayer(true);
        let Some(layer) = icon.layer() else {
            return;
        };
        // The panel is reused while it is open.
        let name = ns_string!("shine");
        // SAFETY: sublayers are only read here.
        let old = unsafe { layer.sublayers() };
        if old.is_some_and(|list| list.iter().any(|l| l.name().is_some_and(|n| &*n == name))) {
            return;
        }
        let bounds = layer.bounds();
        let width = bounds.size.width;
        // Only the clover itself catches the light.
        let shape = CALayer::new();
        shape.setFrame(bounds);
        // SAFETY: a layer accepts an NSImage as its contents.
        unsafe { shape.setContents(Some(image)) };
        let glass = CALayer::new();
        glass.setFrame(bounds);
        glass.setName(Some(name));
        // Above the image view's own picture.
        glass.setZPosition(1.0);
        // SAFETY: the mask is a fresh layer without a superlayer.
        unsafe { glass.setMask(Some(&shape)) };

        let light = CALayer::new();
        light.addSublayer(&spot([width * 0.42, width * 0.17], [0.0, 0.0], 0.75));
        light.addSublayer(&spot([width * 0.3, width * 0.05], [0.0, 0.0], 1.0));
        glass.addSublayer(&light);

        let (mut times, mut places, mut turns, mut levels) = (vec![], vec![], vec![], vec![]);
        for step in 0..=STEPS {
            let time = step as f64 / STEPS as f64;
            // Starts and ends gently.
            let ([x, y], [dx, dy]) = edge(time * time * (3.0 - 2.0 * time));
            times.push(NSNumber::new_f64(time * TRAVEL));
            let unit = width / 1024.0;
            places.push(NSValue::new(CGPoint::new(x * unit, width - y * unit)));
            turns.push(NSNumber::new_f64((-dy).atan2(dx)));
            levels.push(NSNumber::new_f64((time.min(1.0 - time) * 6.0).min(1.0)));
        }
        // Out of sight until the next run.
        times.push(NSNumber::new_f64(1.0));
        places.extend(places.last().cloned());
        turns.extend(turns.last().cloned());
        levels.push(NSNumber::new_f64(0.0));
        let times = NSArray::from_retained_slice(&times);
        let places = NSArray::from_retained_slice(&places);
        let turns = NSArray::from_retained_slice(&turns);
        let levels = NSArray::from_retained_slice(&levels);
        // SAFETY: only the element type is widened; the arrays are read.
        let tracks: [(&NSString, &NSArray); 3] = unsafe {
            [
                (ns_string!("position"), places.cast_unchecked()),
                (ns_string!("transform.rotation.z"), turns.cast_unchecked()),
                (ns_string!("opacity"), levels.cast_unchecked()),
            ]
        };
        light.setOpacity(0.0);
        for (key, values) in tracks {
            let track = CAKeyframeAnimation::animationWithKeyPath(Some(key));
            // SAFETY: points for the position, numbers for the other two.
            unsafe { track.setValues(Some(values)) };
            track.setKeyTimes(Some(&times));
            track.setDuration(SECONDS);
            track.setRepeatCount(f32::INFINITY);
            light.addAnimation_forKey(&track, Some(key));
        }
        layer.addSublayer(&glass);
    }

    /// The system's standard About panel. Its icon is given here: without an
    /// app bundle the panel shows a folder.
    #[allow(unsafe_code)]
    pub fn show(game: &str, engine: &str) {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let link = REPOSITORY.trim_start_matches("https://");
        let text = format!("{game}\nEngine: {engine}\n\nBy xmoe and Contributors\n{link}");
        let units = |s: &str| s.encode_utf16().count();
        let all = NSRange::new(0, units(&text));
        let tail = NSRange::new(all.length - units(link), units(link));
        let credits = NSMutableAttributedString::initWithString(
            NSMutableAttributedString::alloc(),
            &NSString::from_str(&text),
        );
        let centred = NSMutableParagraphStyle::new();
        centred.setAlignment(NSTextAlignment::Center);
        // SAFETY: every attribute and panel key has the value type AppKit
        // documents for it, both ranges lie inside the string, and this is the
        // main thread.
        unsafe {
            credits.addAttribute_value_range(NSParagraphStyleAttributeName, &centred, all);
            credits.addAttribute_value_range(
                NSFontAttributeName,
                &NSFont::systemFontOfSize(NSFont::smallSystemFontSize()),
                all,
            );
            credits.addAttribute_value_range(
                NSForegroundColorAttributeName,
                &NSColor::labelColor(),
                all,
            );
            credits.addAttribute_value_range(
                NSLinkAttributeName,
                &NSString::from_str(REPOSITORY),
                tail,
            );
            let version = NSString::from_str(VERSION);
            // The panel puts it in brackets after the version.
            let commit = NSString::from_str(COMMIT);
            let mut values: Vec<&AnyObject> = vec![
                ns_string!("CrySirror"),
                &version,
                &commit,
                &credits,
                ns_string!("Mozilla Public License 2.0"),
            ];
            let mut keys = vec![
                NSAboutPanelOptionApplicationName,
                NSAboutPanelOptionApplicationVersion,
                NSAboutPanelOptionVersion,
                NSAboutPanelOptionCredits,
                ns_string!("Copyright"),
            ];
            let icon = crate::dock_icon::image();
            if let Some(icon) = &icon {
                keys.push(NSAboutPanelOptionApplicationIcon);
                values.push(icon);
            }
            let app = NSApplication::sharedApplication(main);
            app.orderFrontStandardAboutPanelWithOptions(&NSDictionary::from_slices(&keys, &values));
            if let Some(icon) = &icon {
                shine(&app, icon);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_link_is_encoded_and_keeps_the_home_folder_out() {
        let error = shareable("read /Users/me/games/a b.ykg: no plane", Some("/Users/me"));
        assert_eq!(error, "read ~/games/a b.ykg: no plane");
        let url = issue_url("yuka", Some(&error));
        assert!(url.starts_with("https://github.com/xmoezzz/CrySirror/issues/new?title=%5Byuka%5D%20"));
        assert!(url.contains("a%20b.ykg") && !url.contains(' ') && !url.contains("Users"));
        assert_eq!(encoded("é&#"), "%C3%A9%26%23");
    }
}
