//! What the framework says by itself, in the language of the user.

use std::cell::Cell;

use crate::locale;

/// What a component says where the app gives it no words of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phrase {
    Back,
    Loading,
    MoveUp,
    MoveDown,
    ClearText,
    Search,
    Increase,
    Decrease,
    New,
    Progress,
    Switch,
    Slider,
    Wheel,
    PreviousMonth,
    NextMonth,
    Month,
    Year,
    Hour,
    Minute,
    AmOrPm,
    Am,
    Pm,
    ShowPassword,
}

// A line for each language, with the words in the order of `Phrase`.
const TABLE: &str = "\
en|Back|Loading|Move up|Move down|Clear text|Search|Increase|Decrease|New|Progress|Switch|Slider|Wheel|Previous month|Next month|Month|Year|Hour|Minute|AM or PM|AM|PM|Show password
ar|رجوع|جارٍ التحميل|تحريك لأعلى|تحريك لأسفل|مسح النص|بحث|زيادة|تقليل|جديد|التقدم|مفتاح|شريط التمرير|المنتقي|الشهر السابق|الشهر التالي|الشهر|السنة|الساعة|الدقيقة|ص أو م|ص|م|إظهار كلمة السر
de|Zurück|Wird geladen|Nach oben bewegen|Nach unten bewegen|Text löschen|Suchen|Erhöhen|Verringern|Neu|Fortschritt|Schalter|Schieberegler|Auswahl|Vorheriger Monat|Nächster Monat|Monat|Jahr|Stunde|Minute|AM oder PM|AM|PM|Passwort einblenden
es|Atrás|Cargando|Mover hacia arriba|Mover hacia abajo|Borrar texto|Buscar|Aumentar|Reducir|Nuevo|Progreso|Interruptor|Regulador|Selector|Mes anterior|Mes siguiente|Mes|Año|Hora|Minuto|a. m. o p. m.|a. m.|p. m.|Mostrar contraseña
fa|بازگشت|در حال بارگذاری|انتقال به بالا|انتقال به پایین|پاک کردن متن|جستجو|افزایش|کاهش|جدید|پیشرفت|کلید|لغزنده|انتخابگر|ماه قبل|ماه بعد|ماه|سال|ساعت|دقیقه|ق.ظ. یا ب.ظ.|ق.ظ.|ب.ظ.|نمایش گذرواژه
fr|Retour|Chargement|Déplacer vers le haut|Déplacer vers le bas|Effacer le texte|Rechercher|Augmenter|Diminuer|Nouveau|Progression|Interrupteur|Curseur|Sélecteur|Mois précédent|Mois suivant|Mois|Année|Heure|Minute|AM ou PM|AM|PM|Afficher le mot de passe
he|אחורה|טוען|הזזה למעלה|הזזה למטה|ניקוי המלל|חיפוש|הגדלה|הקטנה|חדש|התקדמות|מתג|מחוון|בורר|החודש הקודם|החודש הבא|חודש|שנה|שעה|דקה|AM או PM|AM|PM|הצגת הסיסמה
hi|वापस|लोड हो रहा है|ऊपर ले जाएँ|नीचे ले जाएँ|टेक्स्ट साफ़ करें|खोजें|बढ़ाएँ|घटाएँ|नया|प्रगति|स्विच|स्लाइडर|चयनिका|पिछला महीना|अगला महीना|महीना|वर्ष|घंटा|मिनट|AM या PM|AM|PM|पासवर्ड दिखाएँ
id|Kembali|Memuat|Pindahkan ke atas|Pindahkan ke bawah|Bersihkan teks|Cari|Tambah|Kurangi|Baru|Kemajuan|Sakelar|Penggeser|Pemilih|Bulan sebelumnya|Bulan berikutnya|Bulan|Tahun|Jam|Menit|AM atau PM|AM|PM|Tampilkan kata sandi
it|Indietro|Caricamento|Sposta in alto|Sposta in basso|Cancella testo|Cerca|Aumenta|Diminuisci|Nuovo|Avanzamento|Interruttore|Cursore|Selettore|Mese precedente|Mese successivo|Mese|Anno|Ora|Minuto|AM o PM|AM|PM|Mostra la password
ja|戻る|読み込み中|上に移動|下に移動|テキストを消去|検索|増やす|減らす|新着|進行状況|スイッチ|スライダー|ピッカー|前の月|次の月|月|年|時|分|午前または午後|午前|午後|パスワードを表示
ko|뒤로|로드 중|위로 이동|아래로 이동|텍스트 지우기|검색|증가|감소|새 항목|진행 상태|스위치|슬라이더|선택기|이전 달|다음 달|월|연도|시|분|오전 또는 오후|오전|오후|암호 보기
nl|Terug|Laden|Omhoog verplaatsen|Omlaag verplaatsen|Tekst wissen|Zoeken|Verhogen|Verlagen|Nieuw|Voortgang|Schakelaar|Schuifknop|Kiezer|Vorige maand|Volgende maand|Maand|Jaar|Uur|Minuut|AM of PM|AM|PM|Toon wachtwoord
pl|Wstecz|Wczytywanie|Przesuń w górę|Przesuń w dół|Wymaż tekst|Szukaj|Zwiększ|Zmniejsz|Nowe|Postęp|Przełącznik|Suwak|Wybór|Poprzedni miesiąc|Następny miesiąc|Miesiąc|Rok|Godzina|Minuta|AM lub PM|AM|PM|Pokaż hasło
pt|Voltar|Carregando|Mover para cima|Mover para baixo|Limpar texto|Buscar|Aumentar|Diminuir|Novo|Progresso|Interruptor|Controle deslizante|Seletor|Mês anterior|Próximo mês|Mês|Ano|Hora|Minuto|AM ou PM|AM|PM|Mostrar senha
pt-PT|Voltar|A carregar|Mover para cima|Mover para baixo|Limpar texto|Pesquisar|Aumentar|Diminuir|Novo|Progresso|Interruptor|Nivelador|Seletor|Mês anterior|Mês seguinte|Mês|Ano|Hora|Minuto|AM ou PM|AM|PM|Mostrar palavra-passe
ru|Назад|Загрузка|Переместить вверх|Переместить вниз|Очистить текст|Поиск|Увеличить|Уменьшить|Новое|Выполнение|Переключатель|Ползунок|Выбор|Предыдущий месяц|Следующий месяц|Месяц|Год|Час|Минута|AM или PM|AM|PM|Показать пароль
th|ย้อนกลับ|กำลังโหลด|ย้ายขึ้น|ย้ายลง|ล้างข้อความ|ค้นหา|เพิ่ม|ลด|ใหม่|ความคืบหน้า|สวิตช์|แถบเลื่อน|ตัวเลือก|เดือนก่อน|เดือนถัดไป|เดือน|ปี|ชั่วโมง|นาที|AM หรือ PM|AM|PM|แสดงรหัสผ่าน
tr|Geri|Yükleniyor|Yukarıya taşı|Aşağıya taşı|Metni sil|Ara|Artır|Azalt|Yeni|İlerleme|Anahtar|Sürgü|Seçici|Önceki ay|Sonraki ay|Ay|Yıl|Saat|Dakika|ÖÖ veya ÖS|ÖÖ|ÖS|Parolayı göster
uk|Назад|Завантаження|Перемістити вгору|Перемістити вниз|Очистити текст|Пошук|Збільшити|Зменшити|Нове|Перебіг|Перемикач|Повзунок|Селектор|Попередній місяць|Наступний місяць|Місяць|Рік|Година|Хвилина|дп або пп|дп|пп|Показати пароль
ur|واپس|لوڈ ہو رہا ہے|اوپر لے جائیں|نیچے لے جائیں|متن صاف کریں|تلاش کریں|بڑھائیں|کم کریں|نیا|پیش رفت|سوئچ|سلائیڈر|منتخب کنندہ|پچھلا مہینہ|اگلا مہینہ|مہینہ|سال|گھنٹہ|منٹ|AM یا PM|AM|PM|پاس ورڈ دکھائیں
vi|Quay lại|Đang tải|Di chuyển lên|Di chuyển xuống|Xóa văn bản|Tìm kiếm|Tăng|Giảm|Mới|Tiến trình|Công tắc|Thanh trượt|Bộ chọn|Tháng trước|Tháng sau|Tháng|Năm|Giờ|Phút|SA hoặc CH|SA|CH|Hiển thị mật khẩu
zh|返回|正在加载|上移|下移|清除文本|搜索|增加|减少|新内容|进度|开关|滑块|选择器|上个月|下个月|月|年|时|分|上午或下午|上午|下午|显示密码
zh-Hant|返回|載入中|向上移動|向下移動|清除文字|搜尋|增加|減少|新內容|進度|開關|滑桿|選擇器|上個月|下個月|月|年|時|分|上午或下午|上午|下午|顯示密碼
";
const TRADITIONAL_CHINESE: [&str; 4] = ["Hant", "TW", "HK", "MO"];
const EUROPEAN_PORTUGUESE: [&str; 6] = ["PT", "AO", "MZ", "CV", "GW", "ST"];

thread_local! {
    static OF_USER: Cell<Option<&'static str>> = const { Cell::new(None) };
}

impl Phrase {
    /// Returns it in the language of the user, or in English if that is not one of the languages here.
    pub fn text(self) -> &'static str {
        let words = OF_USER.get().unwrap_or_else(|| {
            let words = words_in(&locale().tag);
            OF_USER.set(Some(words));
            words
        });
        self.of(words)
    }

    fn of(self, words: &'static str) -> &'static str {
        words.split('|').nth(self as usize).unwrap_or_default()
    }
}

pub(crate) fn forget_language() {
    OF_USER.set(None);
}

fn words_in(tag: &str) -> &'static str {
    let line_of = |language: &str| {
        let mut lines = TABLE.lines();
        lines.find_map(|line| line.strip_prefix(language)?.strip_prefix('|'))
    };
    let words = line_of(language_of(tag)).or_else(|| line_of("en"));
    words.unwrap_or_default()
}

fn language_of(tag: &str) -> &str {
    let mut parts = tag.split(['-', '_']);
    let language = parts.next().unwrap_or_default();
    let is_any_of = |codes: &[&str]| parts.clone().any(|part| codes.contains(&part));
    match language {
        "iw" => "he",
        "zh" if is_any_of(&TRADITIONAL_CHINESE) && !is_any_of(&["Hans"]) => "zh-Hant",
        "pt" if is_any_of(&EUROPEAN_PORTUGUESE) => "pt-PT",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_phrase() {
        let count = Phrase::ShowPassword as usize + 1;
        for line in TABLE.lines() {
            let words: Vec<_> = line.split('|').skip(1).collect();
            assert_eq!(words.len(), count, "{line}");
            assert!(
                words
                    .iter()
                    .all(|word| word.trim() == *word && !word.is_empty())
            );
        }
    }

    #[test]
    fn a_phrase_is_in_the_language_of_a_phone() {
        let expected = [
            ("en-GB", "Search"),
            ("pt-BR", "Buscar"),
            ("pt", "Buscar"),
            ("pt-PT", "Pesquisar"),
            ("es-419", "Buscar"),
            ("zh-CN", "搜索"),
            ("zh-Hans-HK", "搜索"),
            ("zh-Hant-TW", "搜尋"),
            ("zh-HK", "搜尋"),
            ("de_AT", "Suchen"),
            ("he-IL", "חיפוש"),
            ("iw", "חיפוש"),
        ];
        for (tag, word) in expected {
            assert_eq!(Phrase::Search.of(words_in(tag)), word, "{tag}");
        }
    }

    #[test]
    fn a_language_that_is_not_here_gets_english() {
        for tag in ["fil-PH", "e", "enm", "", "-"] {
            assert_eq!(Phrase::Back.of(words_in(tag)), "Back", "{tag:?}");
        }
    }
}
