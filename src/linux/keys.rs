//! What the keys write.

use x11rb::protocol::xproto::GetKeyboardMappingReply;
use xkeysym::Keysym;

use crate::app::Typed;

pub struct Keys {
    first: u8,
    map: GetKeyboardMappingReply,
    /// An accent that waits for its letter.
    dead: Option<char>,
}

impl Keys {
    pub fn new(first: u8, map: GetKeyboardMappingReply) -> Self {
        Self { first, map, dead: None }
    }

    /// The symbol a key gives with what else is held: Shift, Caps Lock, another layout or
    /// its third level.
    pub fn symbol(&self, code: u8, state: u16) -> Keysym {
        let per = self.map.keysyms_per_keycode as usize;
        let at = code.saturating_sub(self.first) as usize * per;
        let all = self.map.keysyms.get(at..at + per).unwrap_or_default();
        let get = |i: usize| all.get(i).copied().filter(|s| *s != 0);
        let other = state >> 13 & 3 == 1;
        let shift = (state & 1) as usize;
        let base = if other { 2 } else { 0 };
        let base = if state & 0x80 != 0 && get(4).is_some() { 4 } else { base };
        let plain = get(base).or_else(|| get(0)).unwrap_or(0);
        let mut symbol = Keysym::new(get(base + shift).unwrap_or(plain));
        // Caps Lock only counts for letters, and turns Shift around.
        if state & 2 != 0
            && let Some(c) = symbol.key_char().filter(|c| c.is_alphabetic())
        {
            let turned = Keysym::new(get(base + 1 - shift).unwrap_or(plain));
            symbol = match turned.key_char() {
                Some(t) if t.to_lowercase().eq(c.to_lowercase()) => turned,
                _ => symbol,
            };
        }
        symbol
    }

    pub fn typed(&mut self, code: u8, state: u16) -> Option<Typed> {
        let symbol = self.symbol(code, state);
        let key = match symbol {
            Keysym::Left | Keysym::KP_Left => Typed::Left,
            Keysym::Right | Keysym::KP_Right => Typed::Right,
            Keysym::Home | Keysym::KP_Home => Typed::Home,
            Keysym::End | Keysym::KP_End => Typed::End,
            Keysym::Delete | Keysym::KP_Delete => Typed::Delete,
            Keysym::BackSpace => Typed::Back,
            Keysym::Return | Keysym::KP_Enter => Typed::Enter,
            Keysym::Escape => Typed::Escape,
            _ => {
                if let Some(accent) = accent(symbol) {
                    self.dead = Some(accent);
                    return None;
                }
                // Not with Ctrl or Alt.
                let c = symbol.key_char().filter(|c| !c.is_control() && state & 0x0C == 0)?;
                Typed::Text([c].into_iter().chain(self.dead.take()).collect())
            }
        };
        self.dead = None;
        Some(key)
    }
}

/// The accent a dead key puts on the next letter.
fn accent(symbol: Keysym) -> Option<char> {
    Some(match symbol {
        Keysym::dead_grave => '\u{300}',
        Keysym::dead_acute => '\u{301}',
        Keysym::dead_circumflex => '\u{302}',
        Keysym::dead_tilde => '\u{303}',
        Keysym::dead_macron => '\u{304}',
        Keysym::dead_breve => '\u{306}',
        Keysym::dead_abovedot => '\u{307}',
        Keysym::dead_diaeresis => '\u{308}',
        Keysym::dead_abovering => '\u{30A}',
        Keysym::dead_doubleacute => '\u{30B}',
        Keysym::dead_caron => '\u{30C}',
        Keysym::dead_cedilla => '\u{327}',
        Keysym::dead_ogonek => '\u{328}',
        _ => return None,
    })
}
