//! What the return key says, for the button over a keyboard that has none.

use aratu_shell::ReturnKey;

use crate::phrases::words_of_user;

// A line for each language, with the words for next, done, go, search and send.
const TABLE: &str = "\
en|Next|Done|Go|Search|Send
ar|التالي|تم|انتقال|بحث|إرسال
de|Weiter|Fertig|Los|Suchen|Senden
es|Siguiente|Listo|Ir|Buscar|Enviar
fa|بعدی|تمام|برو|جستجو|ارسال
fr|Suivant|Terminé|Aller|Rechercher|Envoyer
he|הבא|סיום|מעבר|חיפוש|שליחה
hi|अगला|पूर्ण|जाएँ|खोजें|भेजें
id|Berikutnya|Selesai|Buka|Cari|Kirim
it|Avanti|Fine|Vai|Cerca|Invia
ja|次へ|完了|実行|検索|送信
ko|다음|완료|이동|검색|보내기
nl|Volgende|Gereed|Ga|Zoek|Stuur
pl|Dalej|Gotowe|Idź|Szukaj|Wyślij
pt|Próximo|Concluído|Ir|Buscar|Enviar
pt-PT|Seguinte|Concluído|Ir|Pesquisar|Enviar
ru|Далее|Готово|Перейти|Найти|Отправить
th|ถัดไป|เสร็จสิ้น|ไป|ค้นหา|ส่ง
tr|Sonraki|Bitti|Git|Ara|Gönder
uk|Далі|Готово|Перейти|Шукати|Надіслати
ur|اگلا|مکمل|جائیں|تلاش کریں|بھیجیں
vi|Tiếp|Xong|Đi|Tìm|Gửi
zh|下一项|完成|前往|搜索|发送
zh-Hant|下一個|完成|前往|搜尋|傳送
";

pub(super) fn word_for(key: ReturnKey) -> &'static str {
    let at = match key {
        ReturnKey::Next => 0,
        ReturnKey::Return | ReturnKey::Done => 1,
        ReturnKey::Go => 2,
        ReturnKey::Search => 3,
        ReturnKey::Send => 4,
    };
    words_of_user(TABLE).split('|').nth(at).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phrases::tests::languages;

    #[test]
    fn every_language_has_a_word_for_every_key() {
        let lines = || TABLE.lines().map(|line| line.split('|'));
        let tags = lines().filter_map(|mut words| words.next());
        assert!(tags.eq(languages()));
        for words in lines() {
            let words: Vec<_> = words.skip(1).collect();
            assert_eq!(words.len(), 5, "{words:?}");
            assert!(
                words
                    .iter()
                    .all(|word| !word.is_empty() && word.trim() == *word)
            );
        }
    }
}
