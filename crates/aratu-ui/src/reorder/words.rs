//! What a screen reader offers for a row, beside the words that a vertical list needs as well.

use crate::phrases::words_of_user;

#[derive(Clone, Copy)]
pub(super) enum Move {
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub(super) enum MoveTo {
    ListBefore,
    ListAfter,
}

// A line for each language, with the words in the order of `Move`.
const ASIDE: &str = "\
en|Move left|Move right
ar|تحريك لليسار|تحريك لليمين
de|Nach links bewegen|Nach rechts bewegen
es|Mover a la izquierda|Mover a la derecha
fa|انتقال به چپ|انتقال به راست
fr|Déplacer vers la gauche|Déplacer vers la droite
he|הזזה שמאלה|הזזה ימינה
hi|बाईं ओर ले जाएँ|दाईं ओर ले जाएँ
id|Pindahkan ke kiri|Pindahkan ke kanan
it|Sposta a sinistra|Sposta a destra
ja|左に移動|右に移動
ko|왼쪽으로 이동|오른쪽으로 이동
nl|Naar links verplaatsen|Naar rechts verplaatsen
pl|Przesuń w lewo|Przesuń w prawo
pt|Mover para a esquerda|Mover para a direita
pt-PT|Mover para a esquerda|Mover para a direita
ru|Переместить влево|Переместить вправо
th|ย้ายไปทางซ้าย|ย้ายไปทางขวา
tr|Sola taşı|Sağa taşı
uk|Перемістити ліворуч|Перемістити праворуч
ur|بائیں لے جائیں|دائیں لے جائیں
vi|Di chuyển sang trái|Di chuyển sang phải
zh|左移|右移
zh-Hant|向左移動|向右移動
";

// In the order of `MoveTo`. An app without a board leaves them out.
const TO_A_LIST: &str = "\
en|Move to the previous list|Move to the next list
ar|نقل إلى القائمة السابقة|نقل إلى القائمة التالية
de|In die vorherige Liste bewegen|In die nächste Liste bewegen
es|Mover a la lista anterior|Mover a la lista siguiente
fa|انتقال به فهرست قبلی|انتقال به فهرست بعدی
fr|Déplacer vers la liste précédente|Déplacer vers la liste suivante
he|העברה לרשימה הקודמת|העברה לרשימה הבאה
hi|पिछली सूची में ले जाएँ|अगली सूची में ले जाएँ
id|Pindahkan ke daftar sebelumnya|Pindahkan ke daftar berikutnya
it|Sposta nell’elenco precedente|Sposta nell’elenco successivo
ja|前のリストに移動|次のリストに移動
ko|이전 목록으로 이동|다음 목록으로 이동
nl|Naar vorige lijst verplaatsen|Naar volgende lijst verplaatsen
pl|Przenieś do poprzedniej listy|Przenieś do następnej listy
pt|Mover para a lista anterior|Mover para a próxima lista
pt-PT|Mover para a lista anterior|Mover para a lista seguinte
ru|Переместить в предыдущий список|Переместить в следующий список
th|ย้ายไปยังรายการก่อนหน้า|ย้ายไปยังรายการถัดไป
tr|Önceki listeye taşı|Sonraki listeye taşı
uk|Перемістити до попереднього списку|Перемістити до наступного списку
ur|پچھلی فہرست میں لے جائیں|اگلی فہرست میں لے جائیں
vi|Chuyển đến danh sách trước|Chuyển đến danh sách sau
zh|移到上一个列表|移到下一个列表
zh-Hant|移至上一個列表|移至下一個列表
";

fn word(table: &'static str, at: usize) -> &'static str {
    words_of_user(table).split('|').nth(at).unwrap_or_default()
}

impl Move {
    pub(super) fn text(self) -> &'static str {
        word(ASIDE, self as usize)
    }
}

impl MoveTo {
    pub(super) fn text(self) -> &'static str {
        word(TO_A_LIST, self as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phrases::tests::languages;

    #[test]
    fn each_language_of_the_framework_has_all_of_them() {
        for table in [ASIDE, TO_A_LIST] {
            let lines = table
                .lines()
                .map(|line| line.split('|').collect::<Vec<_>>());
            let lines: Vec<_> = lines.collect();
            assert!(languages().eq(lines.iter().map(|line| line[0])));
            for line in lines {
                assert_eq!(line.len(), 3, "{line:?}");
                let is_word = |word: &&str| word.trim() == *word && !word.is_empty();
                assert!(line.iter().all(is_word));
            }
        }
    }
}
