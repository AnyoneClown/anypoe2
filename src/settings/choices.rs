//! Settings with a fixed set of options. The ids are what `settings.json` and trade call them.

use serde::{Deserialize, Serialize};

/// A setting with a fixed set of options, in the order the settings page shows them.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [(Self, &'static str)];

    fn label(self) -> &'static str {
        Self::ALL.iter().find(|(value, _)| *value == self).map_or("", |(_, label)| label)
    }
}

/// Declares an option list: variant = "id in settings.json" / "label in the interface".
macro_rules! choice {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $id:literal / $label:literal),+ $(,)? } default $default:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $id)] $variant),+
        }

        impl Default for $name {
            fn default() -> Self {
                Self::$default
            }
        }

        impl Choice for $name {
            const ALL: &'static [(Self, &'static str)] = &[$((Self::$variant, $label)),+];
        }

        impl $name {
            pub fn id(self) -> &'static str {
                match self {
                    $(Self::$variant => $id),+
                }
            }
        }
    };
}

choice! {
    /// Which listings to compare with; the ids are the ones trade uses.
    ListingStatus {
        Securable = "securable" / "Instant buyout",
        Available = "available" / "Instant buyout and in person",
        OnlineLeague = "onlineleague" / "In person, seller online in league",
        Online = "online" / "In person, seller online",
        Any = "any" / "Any, even offline",
    } default Securable
}

choice! {
    /// How old a listing may be; the ids are the ones trade uses.
    ListedWithin {
        Any = "any" / "Any time",
        Hour1 = "1hour" / "Last hour",
        Hours3 = "3hours" / "Last 3 hours",
        Hours12 = "12hours" / "Last 12 hours",
        Day1 = "1day" / "Last day",
        Days3 = "3days" / "Last 3 days",
        Week1 = "1week" / "Last week",
        Weeks2 = "2weeks" / "Last 2 weeks",
        Month1 = "1month" / "Last month",
    } default Any
}

choice! {
    /// Which of the compared listings the suggested price follows.
    PriceTarget {
        Quick = "quick" / "Quick sale",
        Balanced = "balanced" / "Balanced",
        Patient = "patient" / "Patient",
    } default Balanced
}

choice! {
    PriceCurrency {
        Auto = "auto" / "Same as similar listings",
        Exalted = "exalted" / "Exalted Orbs",
        Chaos = "chaos" / "Chaos Orbs",
        Divine = "divine" / "Divine Orbs",
    } default Auto
}

choice! {
    ThemeName {
        Ember = "ember" / "Ember",
        Slate = "slate" / "Slate",
        Abyss = "abyss" / "Abyss",
    } default Ember
}

choice! {
    /// Where the panel appears over the game.
    Side {
        Auto = "auto" / "On the side of the cursor",
        Right = "right" / "Beside the inventory",
        Left = "left" / "Beside the stash",
        Free = "free" / "Where I leave it",
    } default Auto
}

choice! {
    /// `Kind` puts the waystones first, by tier, and then the tablets by type.
    Sort {
        Newest = "newest" / "Newest",
        Price = "price" / "Price",
        Kind = "tier" / "Type",
    } default Newest
}

choice! {
    /// The kind of a tab in the stash: they differ in the place and size of their cells.
    StashTab {
        Off = "off" / "Off",
        Waystones = "waystones" / "Waystone",
        Normal = "normal" / "Normal",
        Quad = "quad" / "Quad",
    } default Waystones
}
