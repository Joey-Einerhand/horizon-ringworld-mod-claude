//! The mod's page in Options > Mods > Config: what each player chooses for themselves. The game
//! draws the page and keeps the values; the server's own options are in `config/ringworld.properties`
//! (`ring::config`).

use mod_api::{Registrar, SettingSpec};

fn toggle(key: &str, default: bool) -> SettingSpec {
    let label = format!("setting.ringworld.{key}");
    let tooltip = format!("{label}.tooltip");
    SettingSpec::toggle(key, label, default).tooltip(tooltip)
}

fn specs() -> Vec<SettingSpec> {
    vec![toggle(crate::atlas::hud::SETTING, true)]
}

pub fn register(registrar: &mut dyn Registrar) {
    for spec in specs() {
        let key = spec.key.clone();
        if let Err(e) = registrar.register_setting(spec) {
            eprintln!("ringworld: setting {key} not registered: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_sound_and_has_its_texts() {
        let lang = include_str!("../assets/ringworld/lang/en_us.json");
        for spec in specs() {
            assert_eq!(spec.check(), Ok(()), "{}", spec.key);
            for text in [Some(&spec.label), spec.tooltip.as_ref()].into_iter().flatten() {
                assert!(lang.contains(&format!("\"{text}\":")), "{text}");
            }
        }
    }
}
