use std::collections::HashSet;
#[derive(Default)]
pub struct Keys(HashSet<u32>);
impl Keys {
    pub fn press(&mut self, id: u32) -> bool {
        self.0.insert(id)
    }
    pub fn release(&mut self, id: u32) {
        self.0.remove(&id);
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[derive(Clone, Copy, Default)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub platform: bool,
}

impl Chord {
    pub fn modifiers(self) -> String {
        [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.platform, "Cmd"),
        ]
        .into_iter()
        .filter_map(|(down, name)| down.then_some(name))
        .collect::<Vec<_>>()
        .join("+")
    }
    pub fn record<const N: usize>(
        self,
        keys: &[String; N],
        index: usize,
        key: &str,
    ) -> crate::Result<[String; N]> {
        let mut result = keys.clone();
        let slot = result.get_mut(index).ok_or("无效快捷键")?;
        *slot = format!("{}+{}", self.modifiers(), key.to_ascii_uppercase());
        validate(&result.each_ref().map(String::as_str))?;
        Ok(result)
    }
}

pub fn reserved_copy(key: &str) -> bool {
    let key = key.trim();
    key.eq_ignore_ascii_case("Ctrl+C")
        || (cfg!(target_os = "macos") && key.eq_ignore_ascii_case("Cmd+C"))
}

pub fn validate(keys: &[&str]) -> crate::Result<()> {
    let mut seen = HashSet::new();
    for key in keys {
        if reserved_copy(key) {
            return Err("这是系统复制快捷键，请换一个组合");
        }
        let lower = key.trim().to_ascii_lowercase();
        let mut parts: Vec<_> = lower.split('+').collect();
        let letter = parts.pop().unwrap_or_default();
        let alphanumeric = letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphanumeric();
        let function = letter
            .strip_prefix('f')
            .and_then(|s| s.parse::<u8>().ok())
            .is_some_and(|n| (1..=24).contains(&n) && letter == format!("f{n}"));
        if !(alphanumeric || function)
            || parts.is_empty()
            || parts
                .iter()
                .any(|m| !matches!(*m, "ctrl" | "alt" | "shift" | "cmd"))
        {
            return Err("请按修饰键和字母、数字或功能键");
        }
        parts.sort_unstable();
        if parts.windows(2).any(|p| p[0] == p[1])
            || !seen.insert((parts.join("+"), letter.to_owned()))
        {
            return Err("此组合已用于其他操作，请换一个");
        }
    }
    Ok(())
}

/// A single edit must keep working bindings and register the edited one.
/// Startup and restoring defaults require all registrations.
pub fn check_bindings<const N: usize>(
    previous: [bool; N],
    active: [bool; N],
    edited: Option<usize>,
) -> crate::Result<()> {
    for (i, bound) in active.into_iter().enumerate() {
        if !bound && (previous[i] || edited.is_none() || edited == Some(i)) {
            return Err("快捷键已被占用，请换一个组合");
        }
    }
    Ok(())
}
