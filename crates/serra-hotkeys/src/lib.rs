//! Global-hotkey bookkeeping and the small platform adapter used by Serra.

use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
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
    pub fn with_handler(_handler: impl Fn(&str) + Send + Sync + 'static) -> Result<Self, String> {
        Self::new()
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
    use std::sync::{mpsc, Arc};
    use std::thread::JoinHandle;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, VK_F1,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PostThreadMessageW, MSG, WM_APP, WM_HOTKEY,
    };

    const COMMAND_MESSAGE: u32 = WM_APP + 37;

    enum Command {
        Register(HotkeyBinding, mpsc::Sender<Result<(), String>>),
        Unregister(String, mpsc::Sender<Result<(), String>>),
        Stop,
    }

    #[derive(Debug)]
    pub struct GlobalHotkeyManager {
        thread_id: u32,
        commands: mpsc::Sender<Command>,
        worker: Option<JoinHandle<()>>,
    }

    impl GlobalHotkeyManager {
        pub fn new() -> Result<Self, String> {
            Self::with_handler(|_| {})
        }
        pub fn with_handler(
            handler: impl Fn(&str) + Send + Sync + 'static,
        ) -> Result<Self, String> {
            let (commands, receiver) = mpsc::channel();
            let (ready_tx, ready_rx) = mpsc::channel();
            let worker = std::thread::Builder::new()
                .name("serra-hotkeys".into())
                .spawn(move || worker(receiver, ready_tx, Arc::new(handler)))
                .map_err(|error| error.to_string())?;
            let thread_id = ready_rx.recv().map_err(|error| error.to_string())?;
            Ok(Self {
                thread_id,
                commands,
                worker: Some(worker),
            })
        }
        pub fn register(&mut self, binding: &HotkeyBinding) -> Result<(), String> {
            let (tx, rx) = mpsc::channel();
            self.commands
                .send(Command::Register(binding.clone(), tx))
                .map_err(|error| error.to_string())?;
            self.wake()?;
            rx.recv().map_err(|error| error.to_string())?
        }
        pub fn unregister(&mut self, id: &str) -> Result<(), String> {
            let (tx, rx) = mpsc::channel();
            self.commands
                .send(Command::Unregister(id.to_owned(), tx))
                .map_err(|error| error.to_string())?;
            self.wake()?;
            rx.recv().map_err(|error| error.to_string())?
        }
        fn wake(&self) -> Result<(), String> {
            unsafe { PostThreadMessageW(self.thread_id, COMMAND_MESSAGE, WPARAM(0), LPARAM(0)) }
                .map_err(|error| error.to_string())
        }
    }

    impl Drop for GlobalHotkeyManager {
        fn drop(&mut self) {
            let _ = self.commands.send(Command::Stop);
            let _ = self.wake();
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }

    fn worker(
        receiver: mpsc::Receiver<Command>,
        ready: mpsc::Sender<u32>,
        handler: Arc<dyn Fn(&str) + Send + Sync>,
    ) {
        let _ = ready.send(unsafe { GetCurrentThreadId() });
        let mut ids = HashMap::<String, i32>::new();
        let mut reverse = HashMap::<i32, String>::new();
        let mut next_id = 1;
        loop {
            let mut message = MSG::default();
            if unsafe { GetMessageW(&mut message, None, 0, 0) }.0 <= 0 {
                break;
            }
            if message.message == WM_HOTKEY {
                if let Some(id) = reverse.get(&(message.wParam.0 as i32)) {
                    handler(id);
                }
            } else if message.message == COMMAND_MESSAGE {
                while let Ok(command) = receiver.try_recv() {
                    match command {
                        Command::Register(binding, response) => {
                            if let Some(old) = ids.remove(&binding.id) {
                                reverse.remove(&old);
                                let _ = unsafe { UnregisterHotKey(None, old) };
                            }
                            let result =
                                parse_windows_combo(&binding.combo).and_then(|(modifiers, key)| {
                                    unsafe { RegisterHotKey(None, next_id, modifiers, key) }
                                        .map_err(|error| {
                                            format!("could not register {}: {error}", binding.combo)
                                        })?;
                                    ids.insert(binding.id.clone(), next_id);
                                    reverse.insert(next_id, binding.id);
                                    next_id += 1;
                                    Ok(())
                                });
                            let _ = response.send(result);
                        }
                        Command::Unregister(id, response) => {
                            let result = if let Some(native_id) = ids.remove(&id) {
                                reverse.remove(&native_id);
                                unsafe { UnregisterHotKey(None, native_id) }
                                    .map_err(|error| error.to_string())
                            } else {
                                Ok(())
                            };
                            let _ = response.send(result);
                        }
                        Command::Stop => {
                            for id in ids.values() {
                                let _ = unsafe { UnregisterHotKey(None, *id) };
                            }
                            return;
                        }
                    }
                }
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
