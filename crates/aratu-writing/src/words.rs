//! What the buttons of a format bar say to a screen reader, in the language of the user.

use aratu_ui::words_of_user;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    Heading,
    Bold,
    Italic,
    Underline,
    Strike,
    Bullets,
    Numbers,
    Checks,
    Quote,
    Code,
    Indent,
    Outdent,
    Undo,
    Redo,
}

// A line for each language, with the words in the order of `Word`.
const TABLE: &str = "\
en|Heading|Bold|Italic|Underline|Strikethrough|Bulleted list|Numbered list|Checklist|Quote|Code|Increase indent|Decrease indent|Undo|Redo
ar|عنوان|غامق|مائل|تسطير|يتوسطه خط|قائمة نقطية|قائمة مرقمة|قائمة تحقق|اقتباس|رمز برمجي|زيادة المسافة البادئة|إنقاص المسافة البادئة|تراجع|إعادة
de|Überschrift|Fett|Kursiv|Unterstrichen|Durchgestrichen|Aufzählung|Nummerierte Liste|Checkliste|Zitat|Code|Einzug vergrößern|Einzug verkleinern|Rückgängig|Wiederholen
es|Título|Negrita|Cursiva|Subrayado|Tachado|Lista con viñetas|Lista numerada|Lista de tareas|Cita|Código|Aumentar sangría|Reducir sangría|Deshacer|Rehacer
fa|عنوان|پررنگ|مورب|زیرخط|خط‌خورده|فهرست گلوله‌ای|فهرست شماره‌دار|فهرست بررسی|نقل قول|کد|افزایش تورفتگی|کاهش تورفتگی|واگرد|انجام مجدد
fr|Titre|Gras|Italique|Souligné|Barré|Liste à puces|Liste numérotée|Liste de contrôle|Citation|Code|Augmenter le retrait|Diminuer le retrait|Annuler|Rétablir
he|כותרת|מודגש|נטוי|קו תחתון|קו חוצה|רשימת תבליטים|רשימה ממוספרת|רשימת משימות|ציטוט|קוד|הגדלת הכניסה|הקטנת הכניסה|ביטול|ביצוע חוזר
hi|शीर्षक|बोल्ड|इटैलिक|रेखांकित|स्ट्राइकथ्रू|बुलेट वाली सूची|क्रमांकित सूची|चेकलिस्ट|उद्धरण|कोड|इंडेंट बढ़ाएँ|इंडेंट घटाएँ|पहले जैसा करें|फिर से करें
id|Judul|Tebal|Miring|Garis bawah|Coret|Daftar berbutir|Daftar bernomor|Daftar periksa|Kutipan|Kode|Tambah indentasi|Kurangi indentasi|Urungkan|Ulangi
it|Titolo|Grassetto|Corsivo|Sottolineato|Barrato|Elenco puntato|Elenco numerato|Elenco di controllo|Citazione|Codice|Aumenta rientro|Riduci rientro|Annulla|Ripeti
ja|見出し|太字|斜体|下線|取り消し線|箇条書き|番号付きリスト|チェックリスト|引用|コード|インデントを増やす|インデントを減らす|元に戻す|やり直す
ko|제목|굵게|기울임꼴|밑줄|취소선|글머리 기호 목록|번호 매기기 목록|체크리스트|인용|코드|들여쓰기|내어쓰기|실행 취소|다시 실행
nl|Kop|Vet|Cursief|Onderstrepen|Doorhalen|Lijst met opsommingstekens|Genummerde lijst|Checklist|Citaat|Code|Inspringing vergroten|Inspringing verkleinen|Ongedaan maken|Opnieuw
pl|Nagłówek|Pogrubienie|Kursywa|Podkreślenie|Przekreślenie|Lista punktowana|Lista numerowana|Lista kontrolna|Cytat|Kod|Zwiększ wcięcie|Zmniejsz wcięcie|Cofnij|Ponów
pt|Título|Negrito|Itálico|Sublinhado|Tachado|Lista com marcadores|Lista numerada|Lista de tarefas|Citação|Código|Aumentar recuo|Diminuir recuo|Desfazer|Refazer
pt-PT|Título|Negrito|Itálico|Sublinhado|Rasurado|Lista com marcas|Lista numerada|Lista de verificação|Citação|Código|Aumentar avanço|Diminuir avanço|Anular|Refazer
ru|Заголовок|Полужирный|Курсив|Подчёркнутый|Зачёркнутый|Маркированный список|Нумерованный список|Список задач|Цитата|Код|Увеличить отступ|Уменьшить отступ|Отменить|Повторить
th|หัวเรื่อง|ตัวหนา|ตัวเอียง|ขีดเส้นใต้|ขีดทับ|รายการหัวข้อย่อย|รายการลำดับเลข|รายการตรวจสอบ|คำพูดอ้างอิง|โค้ด|เพิ่มการเยื้อง|ลดการเยื้อง|เลิกทำ|ทำซ้ำ
tr|Başlık|Kalın|İtalik|Altı çizili|Üstü çizili|Madde işaretli liste|Numaralı liste|Yapılacaklar listesi|Alıntı|Kod|Girintiyi artır|Girintiyi azalt|Geri al|Yinele
uk|Заголовок|Жирний|Курсив|Підкреслений|Закреслений|Маркований список|Нумерований список|Список завдань|Цитата|Код|Збільшити відступ|Зменшити відступ|Скасувати|Повторити
ur|سرخی|بولڈ|ترچھا|زیر خط|خط کشیدہ|بلٹ والی فہرست|نمبر والی فہرست|چیک لسٹ|اقتباس|کوڈ|حاشیہ بڑھائیں|حاشیہ گھٹائیں|کالعدم کریں|دوبارہ کریں
vi|Tiêu đề|Đậm|Nghiêng|Gạch chân|Gạch ngang|Danh sách dấu đầu dòng|Danh sách đánh số|Danh sách kiểm tra|Trích dẫn|Mã|Tăng thụt lề|Giảm thụt lề|Hoàn tác|Làm lại
zh|标题|粗体|斜体|下划线|删除线|项目符号列表|编号列表|核对清单|引用|代码|增加缩进|减少缩进|撤销|重做
zh-Hant|標題|粗體|斜體|底線|刪除線|項目符號清單|編號清單|核對清單|引用|程式碼|增加縮排|減少縮排|復原|重做";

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
            assert_eq!(words.len(), Word::Redo as usize + 1, "{line}");
            let is_a_word = |word: &&str| !word.is_empty() && word.trim() == *word;
            assert!(words.iter().all(is_a_word), "{line}");
        }
        assert_eq!(Word::Strike.text(), "Strikethrough");
    }
}
