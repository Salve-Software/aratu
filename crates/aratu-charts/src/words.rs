//! What a chart says by itself, in the language of the user.

use aratu_ui::words_of_user;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    Highest,
    Lowest,
    Last,
    NoData,
    Other,
}

// A line for each language, with the words in the order of `Word`.
const TABLE: &str = "\
en|Highest|Lowest|Last|No data|Other
ar|الأعلى|الأدنى|الأخير|لا توجد بيانات|أخرى
de|Höchster Wert|Niedrigster Wert|Letzter Wert|Keine Daten|Sonstige
es|Máximo|Mínimo|Último|Sin datos|Otros
fa|بیشترین|کمترین|آخرین|داده‌ای نیست|سایر
fr|Maximum|Minimum|Dernier|Aucune donnée|Autres
he|הגבוה ביותר|הנמוך ביותר|האחרון|אין נתונים|אחר
hi|सबसे अधिक|सबसे कम|आखिरी|कोई डेटा नहीं|अन्य
id|Tertinggi|Terendah|Terakhir|Tidak ada data|Lainnya
it|Massimo|Minimo|Ultimo|Nessun dato|Altro
ja|最高|最低|最新|データなし|その他
ko|최고|최저|최근|데이터 없음|기타
nl|Hoogste|Laagste|Laatste|Geen gegevens|Overig
pl|Najwyższa wartość|Najniższa wartość|Ostatnia wartość|Brak danych|Inne
pt|Máximo|Mínimo|Último|Sem dados|Outros
pt-PT|Máximo|Mínimo|Último|Sem dados|Outros
ru|Максимум|Минимум|Последнее значение|Нет данных|Другое
th|สูงสุด|ต่ำสุด|ล่าสุด|ไม่มีข้อมูล|อื่นๆ
tr|En yüksek|En düşük|Son|Veri yok|Diğer
uk|Максимум|Мінімум|Останнє значення|Немає даних|Інше
ur|سب سے زیادہ|سب سے کم|آخری|کوئی ڈیٹا نہیں|دیگر
vi|Cao nhất|Thấp nhất|Gần nhất|Không có dữ liệu|Khác
zh|最高|最低|最新|暂无数据|其他
zh-Hant|最高|最低|最新|沒有資料|其他";

impl Word {
    pub(crate) fn text(self) -> &'static str {
        let mut words = words_of_user(TABLE).split('|');
        words.nth(self as usize).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_word() {
        assert_eq!(TABLE.lines().count(), 24);
        for line in TABLE.lines() {
            let words: Vec<&str> = line.split('|').skip(1).collect();
            assert_eq!(words.len(), Word::Other as usize + 1, "{line}");
            assert!(
                words
                    .iter()
                    .all(|word| !word.is_empty() && word.trim() == *word),
                "{line}"
            );
        }
        assert_eq!(Word::Lowest.text(), "Lowest");
    }
}
