//! Shared auto.app/1 admission rules for the package builder and the desktop.
//! The launcher may render a separate XDG menu. Its command is never the
//! executable field of the desktop file embedded in a checked A2R package.

pub const AUNIX_RELEASE_STATUS: &str = "digest-only-unsigned-m3-w2";

pub fn verify_desktop_entry(text: &str, app_id: &str, binary: &str) -> Result<(), String> {
    let mut fields = [
        ("Type", "Application", false),
        ("X-AutoOS-AppId", app_id, false),
        ("X-AutoOS-Engine", "a2r", false),
        ("Exec", binary, false),
    ];
    let mut in_entry = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !in_entry && line == "[Desktop Entry]" {
            in_entry = true;
            continue;
        }
        if !in_entry || line.starts_with('[') {
            return Err("expected exactly one [Desktop Entry] group".into());
        }
        let (key, value) = line.split_once('=').ok_or("malformed desktop field")?;
        if let Some((name, expected, seen)) = fields.iter_mut().find(|f| f.0 == key.trim()) {
            if *seen || value.trim() != *expected {
                return Err(format!("duplicate or mismatched {name} (expected {expected})"));
            }
            *seen = true;
        }
    }
    if let Some((name, _, _)) = fields.iter().find(|f| !f.2) {
        return Err(format!("missing {name}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_and_launcher_have_distinct_commands() {
        let canonical = "[Desktop Entry]\nType=Application\nName=Counter\nExec=autonix-counter\n\
                         X-AutoOS-AppId=counter\nX-AutoOS-Engine=a2r\n";
        let check = |s: &str| verify_desktop_entry(s, "counter", "autonix-counter");
        check(canonical).unwrap();
        check(&canonical.replace('\n', "\r\n")).unwrap();
        for broken in [
            canonical.replace("Type=Application", "Type=Link"),
            canonical.replace("X-AutoOS-Engine=a2r", ""),
            canonical.replace("Engine=a2r", "Engine=av"),
            canonical.replace("AppId=counter", "AppId=other"),
            canonical.replace("Exec=autonix-counter", "Exec=autonix-counter-old"),
            canonical.replace("Exec=autonix-counter", "Exec=ui-desktop --launch-installed counter"),
            format!("{canonical}Exec=autonix-counter\n"),
            format!("{canonical}X-AutoOS-Engine=a2r\n"),
            format!("{canonical}[Desktop Entry]\n"),
        ] {
            assert!(check(&broken).is_err(), "{broken}");
        }
    }
}
