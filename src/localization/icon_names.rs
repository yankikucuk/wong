//! Spoken and tooltip names of the workspace and container icons
//! (`model::icons::SYMBOLS`, decision 60 b, ADR 0038).
//!
//! SF Symbols carry built-in English descriptions only, and a symbol's
//! name (`figure.and.child.holdinghands`) is not something to read out,
//! so every icon gets a short name per language here. They are kept in a
//! table of their own instead of sixty [`super::Text`] variants because
//! they are keyed by symbol name; a test makes sure every icon of the
//! list has a name in every language, as the exhaustive `match` does for
//! `Text`.

use super::{Language, active_language};

/// One icon's names: the symbol, then English and Turkish.
struct IconName {
    symbol: &'static str,
    english: &'static str,
    turkish: &'static str,
}

const fn named(symbol: &'static str, english: &'static str, turkish: &'static str) -> IconName {
    IconName {
        symbol,
        english,
        turkish,
    }
}

/// Names in the order of `model::icons::SYMBOLS`.
const NAMES: [IconName; 60] = [
    named("house", "Home", "Ev"),
    named("person", "Person", "Kişi"),
    named("person.2", "People", "Kişiler"),
    named("figure.and.child.holdinghands", "Family", "Aile"),
    named("heart", "Heart", "Kalp"),
    named("pawprint", "Pets", "Evcil hayvanlar"),
    named("briefcase", "Work", "İş"),
    named("building.2", "Office", "Ofis"),
    named("doc.text", "Document", "Belge"),
    named("folder", "Folder", "Klasör"),
    named("calendar", "Calendar", "Takvim"),
    named("chart.bar", "Chart", "Grafik"),
    named("envelope", "Mail", "Posta"),
    named("book", "Book", "Kitap"),
    named("graduationcap", "School", "Okul"),
    named("books.vertical", "Library", "Kitaplık"),
    named("pencil", "Pencil", "Kalem"),
    named("backpack", "Backpack", "Sırt çantası"),
    named("lightbulb", "Idea", "Fikir"),
    named("paintpalette", "Palette", "Palet"),
    named("paintbrush", "Brush", "Fırça"),
    named("camera", "Camera", "Kamera"),
    named("photo", "Photo", "Fotoğraf"),
    named("scissors", "Scissors", "Makas"),
    named("wand.and.stars", "Magic", "Sihir"),
    named("music.note", "Music", "Müzik"),
    named("headphones", "Headphones", "Kulaklık"),
    named("film", "Film", "Film"),
    named("tv", "Television", "Televizyon"),
    named("gamecontroller", "Games", "Oyunlar"),
    named("mic", "Microphone", "Mikrofon"),
    named("airplane", "Airplane", "Uçak"),
    named("car", "Car", "Araba"),
    named("tram", "Tram", "Tramvay"),
    named("bicycle", "Bicycle", "Bisiklet"),
    named("map", "Map", "Harita"),
    named("suitcase", "Suitcase", "Bavul"),
    named("cart", "Shopping", "Alışveriş"),
    named("bag", "Bag", "Çanta"),
    named("creditcard", "Card", "Kart"),
    named("building.columns", "Bank", "Banka"),
    named("banknote", "Money", "Para"),
    named("gift", "Gift", "Hediye"),
    named("leaf", "Leaf", "Yaprak"),
    named("tree", "Tree", "Ağaç"),
    named("sun.max", "Sun", "Güneş"),
    named("moon", "Moon", "Ay"),
    named("mountain.2", "Mountains", "Dağlar"),
    named("flame", "Flame", "Alev"),
    named("desktopcomputer", "Desktop", "Masaüstü bilgisayar"),
    named("laptopcomputer", "Laptop", "Dizüstü bilgisayar"),
    named("terminal", "Terminal", "Terminal"),
    named("server.rack", "Server", "Sunucu"),
    named("gearshape", "Settings", "Ayarlar"),
    named("hammer", "Tools", "Aletler"),
    named("star", "Star", "Yıldız"),
    named("flag", "Flag", "Bayrak"),
    named("globe", "Globe", "Dünya"),
    named("lock.shield", "Privacy", "Gizlilik"),
    named("fork.knife", "Food", "Yemek"),
];

/// The name of icon `symbol` in the interface language; an icon without
/// one (never one of the list) is called by its symbol name.
pub fn icon_name(symbol: &str) -> &str {
    icon_name_in(active_language(), symbol)
}

/// The name of icon `symbol` in `language`.
pub fn icon_name_in(language: Language, symbol: &str) -> &str {
    match NAMES.iter().find(|name| name.symbol == symbol) {
        Some(name) => match language {
            Language::English => name.english,
            Language::Turkish => name.turkish,
        },
        None => symbol,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::icons::SYMBOLS;

    #[test]
    fn every_icon_has_a_name_in_every_language() {
        let named_symbols: Vec<&str> = NAMES.iter().map(|name| name.symbol).collect();
        assert_eq!(named_symbols, SYMBOLS, "names follow the icon list");
        for name in &NAMES {
            assert!(!name.english.is_empty() && !name.turkish.is_empty());
        }
    }

    #[test]
    fn names_follow_the_language() {
        assert_eq!(icon_name_in(Language::English, "building.columns"), "Bank");
        assert_eq!(icon_name_in(Language::Turkish, "building.columns"), "Banka");
        assert_eq!(icon_name_in(Language::Turkish, "unknown"), "unknown");
    }
}
