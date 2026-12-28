//! What a screen reader calls a map, in the language of the user.

use aratu_ui::words_of_user;

const TABLE: &str = "\
en|Map
ar|خريطة
de|Karte
es|Mapa
fa|نقشه
fr|Carte
he|מפה
hi|मानचित्र
id|Peta
it|Mappa
ja|地図
ko|지도
nl|Kaart
pl|Mapa
pt|Mapa
pt-PT|Mapa
ru|Карта
th|แผนที่
tr|Harita
uk|Карта
ur|نقشہ
vi|Bản đồ
zh|地图
zh-Hant|地圖";

pub(crate) fn map() -> &'static str {
    words_of_user(TABLE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_has_a_word_in_every_language() {
        assert_eq!(TABLE.lines().count(), 24);
        let has_one = |line: &str| {
            line.split('|')
                .nth(1)
                .is_some_and(|word| word.trim() == word)
        };
        assert!(TABLE.lines().all(has_one));
        assert_eq!(map(), "Map");
    }
}
