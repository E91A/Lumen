use super::{
    files::includes,
    view::{Action, View},
    Context,
};
use crate::ui::{Font, Rect, Symbol};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Client {
    #[default]
    Riot,
    Epic,
}

impl Client {
    pub fn name(self) -> &'static str {
        match self {
            Self::Riot => "Riot Client",
            Self::Epic => "Epic Games",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Riot => Self::Epic,
            Self::Epic => Self::Riot,
        }
    }

    pub fn exit_code(self) -> u8 {
        match self {
            Self::Riot => 0x50,
            Self::Epic => 0x51,
        }
    }
}

#[derive(Default, Clone, Copy)]
pub struct Clients(u8);

impl Clients {
    pub fn decode(byte: u8) -> Self {
        Self(if (b'1'..=b'3').contains(&byte) {
            byte - b'0'
        } else {
            0
        })
    }

    pub fn has(self, client: Client) -> bool {
        self.0
            & match client {
                Client::Riot => 1,
                Client::Epic => 2,
            }
            != 0
    }
}

pub(super) fn matches(q: &str) -> bool {
    [
        "Fortnite",
        "Easy Anti-Cheat",
        "EAC",
        "Riot Client",
        "Epic Games",
        "VALORANT",
        "League of Legends",
        "Vanguard",
    ]
    .iter()
    .any(|name| includes(name, q))
}

pub fn draw(v: &mut View<'_, '_>, area: Rect, ctx: &Context<'_>, selected: Client) {
    let r = area.inset(26);
    let t = v.theme;
    let handoff = ctx.stats.game_clients.0 != 0;
    v.c.text(r.x, r.y, "Game compatibility", Font::Title, t.ink);
    v.c.truncate(
        r.at(0, 36, r.w, 28),
        "These games require anti-cheat software unavailable in Lumen.",
        Font::Body,
        t.body,
    );
    for (i, (client, title, service)) in [
        (
            Client::Riot,
            "VALORANT and League of Legends",
            "Riot Client    ·    Vanguard",
        ),
        (
            Client::Epic,
            "Fortnite",
            "Epic Games Launcher    ·    Easy Anti-Cheat",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let row = r.at(0, 84 + i as i32 * 85, r.w, 84);
        v.c.fill(row.at(0, 0, r.w, 1), t.line);
        if client == selected {
            v.c.round(row.at(0, 28, 3, 28), 1, t.accent);
        }
        v.c.text(row.x + 18, row.y + 19, title, Font::Bold, t.ink);
        v.c.text(row.x + 18, row.y + 44, service, Font::Text, t.muted);
        let button = row.at(row.w - 155, 25, 154, 34);
        if ctx.stats.game_clients.has(client) {
            v.button(
                button,
                match client {
                    Client::Riot => "Open Riot Client",
                    Client::Epic => "Open Epic Games",
                },
                Action::Game(client),
                false,
            );
        } else {
            v.c.label(button, "Unsupported", Font::Text, t.muted);
        }
    }
    v.c.fill(r.at(0, 254, r.w, 1), t.line);
    let info = r.at(0, r.h - 71, r.w, 71);
    v.c.symbol(Symbol::Shield, info.at(0, 4, 27, 32), 20, t.body);
    let (title, details) = if handoff {
        (
            "Before a client opens",
            "Save and exit Lumen, then approve the verified client in Windows.",
        )
    } else {
        (
            "Kernel protection",
            "Lumen keeps Windows programs in user mode. Kernel drivers cannot run.",
        )
    };
    v.c.text(info.x + 36, info.y + 9, title, Font::Bold, t.ink);
    v.c.truncate(
        info.at(36, 31, info.w - 36, 28),
        details,
        Font::Text,
        t.body,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_and_unknown_clients_are_never_offered() {
        for value in 0..=u8::MAX {
            let clients = Clients::decode(value);
            assert_eq!(clients.has(Client::Riot), matches!(value, b'1' | b'3'));
            assert_eq!(clients.has(Client::Epic), matches!(value, b'2' | b'3'));
        }
        assert!(matches("fortnite") && matches("eac") && matches("vanguard"));
    }
}
