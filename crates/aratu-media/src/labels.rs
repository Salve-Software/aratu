//! What a screen reader calls the buttons on the lock screen of Android.

use aratu_ui::words_of_user;

// A line for each language, with the words in the order of the numbers in `Controls`.
const TABLE: &str = "\
en|Play|Pause|Next|Previous|Forward 15 seconds|Back 15 seconds
ar|تشغيل|إيقاف مؤقت|التالي|السابق|تقديم 15 ثانية|ترجيع 15 ثانية
de|Wiedergeben|Pausieren|Weiter|Zurück|15 Sekunden vor|15 Sekunden zurück
es|Reproducir|Pausar|Siguiente|Anterior|Avanzar 15 segundos|Retroceder 15 segundos
fa|پخش|مکث|بعدی|قبلی|۱۵ ثانیه جلو|۱۵ ثانیه عقب
fr|Lire|Mettre en pause|Suivant|Précédent|Avancer de 15 secondes|Reculer de 15 secondes
he|הפעלה|השהיה|הבא|הקודם|15 שניות קדימה|15 שניות אחורה
hi|चलाएँ|रोकें|अगला|पिछला|15 सेकंड आगे|15 सेकंड पीछे
id|Putar|Jeda|Berikutnya|Sebelumnya|Maju 15 detik|Mundur 15 detik
it|Riproduci|Metti in pausa|Successivo|Precedente|Avanti di 15 secondi|Indietro di 15 secondi
ja|再生|一時停止|次へ|前へ|15秒進む|15秒戻る
ko|재생|일시중지|다음|이전|15초 앞으로|15초 뒤로
nl|Afspelen|Pauzeren|Volgende|Vorige|15 seconden vooruit|15 seconden terug
pl|Odtwórz|Wstrzymaj|Następny|Poprzedni|15 sekund do przodu|15 sekund do tyłu
pt|Reproduzir|Pausar|Próximo|Anterior|Avançar 15 segundos|Voltar 15 segundos
pt-PT|Reproduzir|Pausar|Seguinte|Anterior|Avançar 15 segundos|Recuar 15 segundos
ru|Воспроизвести|Приостановить|Далее|Назад|Вперёд на 15 секунд|Назад на 15 секунд
th|เล่น|หยุดชั่วคราว|ถัดไป|ก่อนหน้า|ไปข้างหน้า 15 วินาที|ย้อนกลับ 15 วินาที
tr|Oynat|Duraklat|Sonraki|Önceki|15 saniye ileri|15 saniye geri
uk|Відтворити|Призупинити|Далі|Назад|Вперед на 15 секунд|Назад на 15 секунд
ur|چلائیں|روکیں|اگلا|پچھلا|15 سیکنڈ آگے|15 سیکنڈ پیچھے
vi|Phát|Tạm dừng|Tiếp theo|Trước|Tiến 15 giây|Lùi 15 giây
zh|播放|暂停|下一个|上一个|快进 15 秒|快退 15 秒
zh-Hant|播放|暫停|下一個|上一個|快轉 15 秒|倒轉 15 秒
";

pub(crate) fn labels() -> Vec<&'static str> {
    words_of_user(TABLE).split('|').collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_a_label_for_every_button() {
        for line in TABLE.lines() {
            let words: Vec<_> = line.split('|').skip(1).collect();
            assert_eq!(words.len(), labels().len(), "{line}");
            assert!(words.iter().all(|word| !word.trim().is_empty()), "{line}");
        }
    }
}
