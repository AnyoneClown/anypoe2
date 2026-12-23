//! The currencies of the trade site.

/// The name of a currency on trade → a short one for the lists and the full one.
pub fn currency_names(id: &str) -> (&str, &str) {
    match id {
        "exalted" => ("ex", "Exalted Orb"),
        "divine" => ("div", "Divine Orb"),
        "chaos" => ("chaos", "Chaos Orb"),
        "greater-exalted-orb" => ("g. ex", "Greater Exalted Orb"),
        "perfect-exalted-orb" => ("p. ex", "Perfect Exalted Orb"),
        "greater-chaos-orb" => ("g. chaos", "Greater Chaos Orb"),
        "perfect-chaos-orb" => ("p. chaos", "Perfect Chaos Orb"),
        "regal" => ("regal", "Regal Orb"),
        "greater-regal-orb" => ("g. regal", "Greater Regal Orb"),
        "perfect-regal-orb" => ("p. regal", "Perfect Regal Orb"),
        "alch" => ("alch", "Orb of Alchemy"),
        "vaal" => ("vaal", "Vaal Orb"),
        "annul" => ("annul", "Orb of Annulment"),
        "chance" => ("chance", "Orb of Chance"),
        "aug" => ("aug", "Orb of Augmentation"),
        "greater-orb-of-augmentation" => ("g. aug", "Greater Orb of Augmentation"),
        "perfect-orb-of-augmentation" => ("p. aug", "Perfect Orb of Augmentation"),
        "transmute" => ("trans", "Orb of Transmutation"),
        "greater-orb-of-transmutation" => ("g. trans", "Greater Orb of Transmutation"),
        "perfect-orb-of-transmutation" => ("p. trans", "Perfect Orb of Transmutation"),
        "mirror" => ("mirror", "Mirror of Kalandra"),
        other => (other, other),
    }
}
