//! Command-line flags. Used for the first launch and forwarded by the single-instance
//! plugin when Slate is launched again (e.g. from a desktop-environment shortcut such as
//! `slate --quick-add` on Wayland, where global shortcuts cannot be registered).
//!
//! Unknown arguments are ignored (Windows/Linux launchers sometimes append file paths or
//! `--` separators), so a bad flag never prevents the app from starting.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LaunchFlags {
    /// `--quick-add`: open the small quick-add window.
    pub quick_add: bool,
    /// `--open`: open (or focus) the master window.
    pub open: bool,
    /// `--toggle-widget`: show the widget if hidden, hide it if visible.
    pub toggle_widget: bool,
    /// `--autostart`: launched by the OS at sign-in; widget + tray only, never steal focus.
    pub autostart: bool,
}

impl LaunchFlags {
    /// True when no action flag was given (autostart is not an action).
    pub fn is_plain(&self) -> bool {
        !self.quick_add && !self.open && !self.toggle_widget
    }
}

/// Parse arguments *excluding* the program name.
pub fn parse<I, S>(args: I) -> LaunchFlags
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut f = LaunchFlags::default();
    for a in args {
        match a.as_ref().trim() {
            "--quick-add" | "--quickadd" => f.quick_add = true,
            "--open" | "--show" => f.open = true,
            "--toggle-widget" => f.toggle_widget = true,
            "--autostart" => f.autostart = true,
            _ => {}
        }
    }
    f
}

/// Parse a full argv as delivered by the single-instance plugin (first element is the
/// executable path).
pub fn parse_argv(argv: &[String]) -> LaunchFlags {
    parse(argv.iter().skip(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_flags() {
        let f = parse(["--quick-add", "--autostart"]);
        assert!(f.quick_add && f.autostart && !f.open && !f.toggle_widget);
        assert!(!f.is_plain());
        assert!(parse(["--open"]).open);
        assert!(parse(["--toggle-widget"]).toggle_widget);
    }

    #[test]
    fn ignores_unknown_and_empty() {
        let f = parse(["--frobnicate", "", "C:\\file.txt", "--"]);
        assert_eq!(f, LaunchFlags::default());
        assert!(f.is_plain());
        let none: [&str; 0] = [];
        assert!(parse(none).is_plain());
    }

    #[test]
    fn autostart_alone_is_plain() {
        let f = parse(["--autostart"]);
        assert!(f.autostart && f.is_plain());
    }

    #[test]
    fn argv_skips_program_name() {
        let argv = vec!["--open".to_string(), "--quick-add".to_string()];
        let f = parse_argv(&argv);
        assert!(!f.open, "first element is the program path");
        assert!(f.quick_add);
    }
}
