//! The mod's page in Options > Mods > Config. The game draws the page and keeps the values. What
//! the player chooses for themselves (the compass, the Atlas's checkboxes and quality) lives there;
//! the switches for worlds they host are `config/ringworld.properties`' own (`ring::config`), shown
//! on the page and written back to the file.

use crate::atlas::client::{LOD_DETAIL, SHOW_BIOMES, SHOW_MARKERS, SHOW_PLAYER};
use crate::atlas::hud;
use crate::ring::config::{Config, FILE_NAME};
use crate::ring::properties;
use crate::state;
use mod_api::{ClientHost, ConfigPath, Registrar, SettingSpec};
use std::sync::atomic::{AtomicBool, Ordering};

const QUALITY: &str = "quality";
/// The Atlas's checkboxes and the settings that keep them.
static CHECKBOXES: [(&str, &AtomicBool); 3] = [
    ("show_markers", &SHOW_MARKERS),
    ("show_player", &SHOW_PLAYER),
    ("show_biomes", &SHOW_BIOMES),
];

/// A switch of the config file on the page: its setting, its key in the file, its value.
struct Switch {
    setting: &'static str,
    key: &'static str,
    value: fn(&Config) -> bool,
}

const SWITCHES: [Switch; 2] = [
    Switch { setting: "death_markers", key: "deathMarkers", value: |c| c.death_markers },
    Switch {
        setting: "records_single_use",
        key: "atlasRecordsSingleUse",
        value: |c| c.atlas_records_single_use,
    },
];

fn label(key: &str) -> String {
    format!("setting.ringworld.{key}")
}

fn toggle(key: &str, default: bool) -> SettingSpec {
    SettingSpec::toggle(key, label(key), default).tooltip(label(key) + ".tooltip")
}

/// The settings and the heading each stands under.
fn specs() -> Vec<(SettingSpec, &'static str)> {
    let (atlas, host) = ("setting.ringworld.category.atlas", "setting.ringworld.category.host");
    let options = [1, 2, 3].map(|i| format!("{}.{i}", label(QUALITY)));
    let quality = SettingSpec::choice(QUALITY, label(QUALITY), options, 0)
        .tooltip(label(QUALITY) + ".tooltip");
    let mut specs = vec![(toggle(hud::SETTING, true), atlas), (quality, atlas)];
    specs.extend(CHECKBOXES.iter().map(|(key, _)| (toggle(key, true), atlas)));
    let defaults = Config::default();
    specs.extend(SWITCHES.iter().map(|s| (toggle(s.setting, (s.value)(&defaults)), host)));
    specs
}

pub fn register(registrar: &mut dyn Registrar) {
    for (spec, category) in specs() {
        let key = spec.key.clone();
        if let Err(e) = registrar.register_setting(spec) {
            eprintln!("ringworld: setting {key} not registered: {e}");
        } else if let Err(e) = registrar.categorize_setting(&key, category) {
            eprintln!("ringworld: setting {key} has no heading: {e}");
        }
    }
}

/// Take the Atlas's settings from the page.
fn load(host: &dyn ClientHost) {
    for (key, flag) in &CHECKBOXES {
        if let Some(on) = host.setting_bool(key) {
            flag.store(on, Ordering::Relaxed);
        }
    }
    if let Some(quality) = host.setting_choice(QUALITY) {
        LOD_DETAIL.store(quality as u8 + 1, Ordering::Relaxed);
    }
}

/// The Atlas's checkboxes or its slider changed: keep them.
pub fn keep(host: &dyn ClientHost) {
    for (key, flag) in &CHECKBOXES {
        put(host, key, flag.load(Ordering::Relaxed));
    }
    let quality = u32::from(LOD_DETAIL.load(Ordering::Relaxed).max(1) - 1);
    if host.setting_choice(QUALITY) != Some(quality) {
        host.set_setting(crate::MOD_ID, QUALITY, &quality.to_string());
    }
}

fn put(host: &dyn ClientHost, key: &str, on: bool) {
    if host.setting_bool(key) != Some(on) {
        host.set_setting(crate::MOD_ID, key, if on { "true" } else { "false" });
    }
}

/// The client tick: what was kept, once, and the config file's switches as the file has them.
pub fn sync(host: &dyn ClientHost) {
    static LOADED: AtomicBool = AtomicBool::new(false);
    if !LOADED.swap(true, Ordering::Relaxed) {
        load(host);
    }
    if let Ok(config) = state::config() {
        for s in &SWITCHES {
            put(host, s.setting, (s.value)(&config));
        }
    }
}

/// The player changed `key` on the page.
pub fn changed(host: &dyn ClientHost, key: &str) {
    let Some(switch) = SWITCHES.iter().find(|s| s.setting == key) else {
        load(host);
        return;
    };
    let Some(on) = host.setting_bool(key) else { return };
    if let Err(e) = write(host, switch.key, on) {
        eprintln!("ringworld: {FILE_NAME} not changed: {e}");
    }
}

/// Set `key` in the config file, and use it at once: the game notices the file a little later.
fn write(host: &dyn ClientHost, key: &str, on: bool) -> Result<(), String> {
    let path = ConfigPath::new(FILE_NAME).map_err(|e| format!("{e:?}"))?;
    let files = host.config_files();
    let bytes = files.read(&path).map_err(|e| format!("{e:?}"))?;
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    let text = properties::with(&text, key, if on { "true" } else { "false" });
    files.write(&path, text.as_bytes()).map_err(|e| format!("{e:?}"))?;
    state::set_config(Config::parse(&text));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::SettingKind;

    #[test]
    fn every_setting_is_sound_and_has_its_texts() {
        let lang = include_str!("../assets/ringworld/lang/en_us.json");
        for (spec, category) in specs() {
            assert_eq!(spec.check(), Ok(()), "{}", spec.key);
            let mut texts = vec![spec.label.clone(), category.to_owned()];
            texts.extend(spec.tooltip.clone());
            if let SettingKind::Choice { options, .. } = &spec.kind {
                texts.extend(options.iter().cloned());
            }
            for text in texts {
                assert!(lang.contains(&format!("\"{text}\":")), "{text}");
            }
        }
    }

    #[test]
    fn a_switch_reaches_the_file_and_leaves_the_rest() {
        let file = Config::default().to_properties();
        for s in &SWITCHES {
            let was = (s.value)(&Config::default());
            let text = properties::with(&file, s.key, if was { "false" } else { "true" });
            assert_eq!((s.value)(&Config::parse(&text).unwrap()), !was, "{}", s.key);
            assert_eq!(text.lines().count(), file.lines().count());
        }
        // A file from before the switch gets it at its end.
        let old = "# mine\nwidthBlocks=192\n";
        assert_eq!(
            properties::with(old, "deathMarkers", "false"),
            "# mine\nwidthBlocks=192\ndeathMarkers=false\n"
        );
    }
}
