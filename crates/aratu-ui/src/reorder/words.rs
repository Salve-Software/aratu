//! What a screen reader offers for a row of a board, beside what it does in each list.

use crate::phrases::words_of_user;

#[derive(Clone, Copy)]
pub(super) enum Move {
    ToListBefore,
    ToListAfter,
}

// A line for each language, with the words in the order of `Move`.
const TABLE: &str = "\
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

impl Move {
    pub(super) fn text(self) -> &'static str {
        let mut words = words_of_user(TABLE).split('|');
        words.nth(self as usize).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phrases::tests::languages;

    #[test]
    fn each_language_of_the_framework_has_all_of_them() {
        let lines = TABLE
            .lines()
            .map(|line| line.split('|').collect::<Vec<_>>());
        let lines: Vec<_> = lines.collect();
        assert!(languages().eq(lines.iter().map(|line| line[0])));
        for line in lines {
            assert_eq!(line.len(), Move::ToListAfter as usize + 2, "{line:?}");
            assert!(
                line.iter()
                    .all(|word| word.trim() == *word && !word.is_empty())
            );
        }
    }
}
