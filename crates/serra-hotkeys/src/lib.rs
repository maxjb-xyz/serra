//! Global-hotkey bookkeeping and the small platform adapter used by Serra.

use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HotkeyBinding {
    pub id: String,
    pub label: String,
    pub combo: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HotkeyConflict {
    pub requested: HotkeyBinding,
    pub existing: HotkeyBinding,
}

impl fmt::Display for HotkeyConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} is already assigned to {}",
            self.requested.combo, self.existing.label
        )
    }
}

impl std::error::Error for HotkeyConflict {}

#[derive(Clone, Debug, Default)]
pub struct HotkeyRegistry {
    bindings: Vec<HotkeyBinding>,
}

impl HotkeyRegistry {
    #[allow(clippy::result_large_err)]
    pub fn register(&mut self, mut binding: HotkeyBinding) -> Result<(), HotkeyConflict> {
        binding.combo = normalize_combo(&binding.combo);
        if let Some(existing) = self.conflict_for(&binding.combo, &binding.id) {
            return Err(HotkeyConflict {
                requested: binding,
                existing: existing.clone(),
            });
        }
        if let Some(existing) = self.bindings.iter_mut().find(|item| item.id == binding.id) {
            *existing = binding;
        } else {
            self.bindings.push(binding);
        }
        Ok(())
    }

    pub fn unregister(&mut self, id: &str) {
        self.bindings.retain(|binding| binding.id != id);
    }

    pub fn conflict_for(&self, combo: &str, excluding_id: &str) -> Option<&HotkeyBinding> {
        let combo = normalize_combo(combo);
        self.bindings
            .iter()
            .find(|binding| binding.id != excluding_id && binding.combo == combo)
    }

    pub fn bindings(&self) -> &[HotkeyBinding] {
        &self.bindings
    }
}

/// Canonical display order matches the web UI: Ctrl, Alt, Shift, then the key.
pub fn normalize_combo(combo: &str) -> String {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut key = None;
    for part in combo
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            _ => key = Some(normalize_key(part)),
        }
    }
    [
        ctrl.then_some("Ctrl".to_owned()),
        alt.then_some("Alt".to_owned()),
        shift.then_some("Shift".to_owned()),
        key,
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("+")
}

fn normalize_key(key: &str) -> String {
    if key.len() == 1 {
        key.to_ascii_uppercase()
    } else if key.len() > 1
        && key[..1].eq_ignore_ascii_case("f")
        && key[1..].chars().all(|c| c.is_ascii_digit())
    {
        format!("F{}", &key[1..])
    } else {
        key.to_owned()
    }
}

#[cfg(not(windows))]
#[derive(Debug, Default)]
pub struct GlobalHotkeyManager {
    registered: Vec<HotkeyBinding>,
}

#[cfg(not(windows))]
impl GlobalHotkeyManager {
    pub fn new() -> Result<Self, String> {
        Ok(Self::default())
    }
    pub fn register(&mut self, binding: &HotkeyBinding) -> Result<(), String> {
        self.unregister(&binding.id)?;
        self.registered.push(binding.clone());
        Ok(())
    }
    pub fn unregister(&mut self, id: &str) -> Result<(), String> {
        self.registered.retain(|binding| binding.id != id);
        Ok(())
    }
}

#[cfg(windows)]
mod platform {
    use super::{normalize_combo, HotkeyBinding};
    use std::collections::HashMap;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, VK_F1,
    };

    #[derive(Debug, Default)]
    pub struct GlobalHotkeyManager {
        ids: HashMap<String, i32>,
        next_id: i32,
    }

    impl GlobalHotkeyManager {
        pub fn new() -> Result<Self, String> {
            Ok(Self {
                ids: HashMap::new(),
                next_id: 1,
            })
        }
        pub fn register(&mut self, binding: &HotkeyBinding) -> Result<(), String> {
            self.unregister(&binding.id)?;
            let (modifiers, key) = parse_windows_combo(&binding.combo)?;
            let id = self.next_id;
            self.next_id += 1;
            unsafe { RegisterHotKey(None, id, modifiers, key) }
                .map_err(|error| format!("could not register {}: {error}", binding.combo))?;
            self.ids.insert(binding.id.clone(), id);
            Ok(())
        }
        pub fn unregister(&mut self, id: &str) -> Result<(), String> {
            if let Some(native_id) = self.ids.remove(id) {
                unsafe { UnregisterHotKey(None, native_id) }
                    .map_err(|error| format!("could not unregister hotkey: {error}"))?;
            }
            Ok(())
        }
    }

    impl Drop for GlobalHotkeyManager {
        fn drop(&mut self) {
            for id in self.ids.values() {
                let _ = unsafe { UnregisterHotKey(None, *id) };
            }
        }
    }

    fn parse_windows_combo(combo: &str) -> Result<(HOT_KEY_MODIFIERS, u32), String> {
        let normalized = normalize_combo(combo);
        let mut modifiers = HOT_KEY_MODIFIERS(0);
        let mut key = None;
        for part in normalized.split('+') {
            match part {
                "Ctrl" => modifiers |= MOD_CONTROL,
                "Alt" => modifiers |= MOD_ALT,
                "Shift" => modifiers |= MOD_SHIFT,
                value if value.len() == 1 => key = value.chars().next().map(|c| c as u32),
                value if value.starts_with('F') => {
                    let number: u32 = value[1..]
                        .parse()
                        .map_err(|_| format!("unsupported hotkey key: {value}"))?;
                    if !(1..=24).contains(&number) {
                        return Err(format!("unsupported hotkey key: {value}"));
                    }
                    key = Some(VK_F1.0 as u32 + number - 1);
                }
                value => return Err(format!("unsupported hotkey key: {value}")),
            }
        }
        key.map(|key| (modifiers, key))
            .ok_or_else(|| "hotkey must include a non-modifier key".to_owned())
    }
}

#[cfg(windows)]
pub use platform::GlobalHotkeyManager;

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(id: &str, combo: &str) -> HotkeyBinding {
        HotkeyBinding {
            id: id.into(),
            label: id.into(),
            combo: combo.into(),
        }
    }

    #[test]
    fn normalization_is_order_independent() {
        assert_eq!(normalize_combo("shift+f10+CTRL+alt"), "Ctrl+Alt+Shift+F10");
        assert_eq!(normalize_combo("Alt+Ctrl+m"), "Ctrl+Alt+M");
    }

    #[test]
    fn detects_only_other_id_conflicts() {
        let mut registry = HotkeyRegistry::default();
        registry.register(binding("one", "Alt+Ctrl+M")).unwrap();
        assert!(registry.register(binding("two", "ctrl+alt+m")).is_err());
        registry.register(binding("one", "Ctrl+Alt+M")).unwrap();
        registry.register(binding("two", "Ctrl+Alt+N")).unwrap();
    }

    #[test]
    fn register_unregister_round_trip() {
        let mut registry = HotkeyRegistry::default();
        registry.register(binding("one", "Ctrl+M")).unwrap();
        registry.unregister("one");
        assert!(registry.bindings().is_empty());
    }
}
