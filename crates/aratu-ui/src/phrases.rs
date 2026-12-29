//! What the framework says by itself, in the language of the user.

use std::cell::Cell;

#[cfg(feature = "hosted")]
use crate::apps::Kept;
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
    EnterNumber,
    EnterWholeNumber,
    EnterNumberFromTo,
    EnterNumberFrom,
    EnterNumberUpTo,
    Link,
    Tab,
}

// A line for each language, with the words in the order of `Phrase`.
const TABLE: &str = "\
en|Back|Loading|Move up|Move down|Clear text|Search|Increase|Decrease|New|Progress|Switch|Slider|Wheel|Previous month|Next month|Month|Year|Hour|Minute|AM or PM|AM|PM|Show password|Enter a number|Enter a whole number|Enter a number from {} to {}|Enter a number of {} or more|Enter a number of {} or less|Link|Tab
ar|رجوع|جارٍ التحميل|تحريك لأعلى|تحريك لأسفل|مسح النص|بحث|زيادة|تقليل|جديد|التقدم|مفتاح|شريط التمرير|المنتقي|الشهر السابق|الشهر التالي|الشهر|السنة|الساعة|الدقيقة|ص أو م|ص|م|إظهار كلمة السر|أدخل رقمًا|أدخل عددًا صحيحًا|أدخل رقمًا من {} إلى {}|أدخل رقمًا لا يقل عن {}|أدخل رقمًا لا يزيد على {}|رابط|علامة تبويب
de|Zurück|Wird geladen|Nach oben bewegen|Nach unten bewegen|Text löschen|Suchen|Erhöhen|Verringern|Neu|Fortschritt|Schalter|Schieberegler|Auswahl|Vorheriger Monat|Nächster Monat|Monat|Jahr|Stunde|Minute|AM oder PM|AM|PM|Passwort einblenden|Zahl eingeben|Ganze Zahl eingeben|Zahl von {} bis {} eingeben|Zahl ab {} eingeben|Zahl bis {} eingeben|Link|Tab
es|Atrás|Cargando|Mover hacia arriba|Mover hacia abajo|Borrar texto|Buscar|Aumentar|Reducir|Nuevo|Progreso|Interruptor|Regulador|Selector|Mes anterior|Mes siguiente|Mes|Año|Hora|Minuto|a. m. o p. m.|a. m.|p. m.|Mostrar contraseña|Escribe un número|Escribe un número entero|Escribe un número entre {} y {}|Escribe un número de {} o más|Escribe un número de {} o menos|Enlace|Pestaña
fa|بازگشت|در حال بارگذاری|انتقال به بالا|انتقال به پایین|پاک کردن متن|جستجو|افزایش|کاهش|جدید|پیشرفت|کلید|لغزنده|انتخابگر|ماه قبل|ماه بعد|ماه|سال|ساعت|دقیقه|ق.ظ. یا ب.ظ.|ق.ظ.|ب.ظ.|نمایش گذرواژه|یک عدد وارد کنید|یک عدد صحیح وارد کنید|عددی از {} تا {} وارد کنید|عددی حداقل {} وارد کنید|عددی حداکثر {} وارد کنید|پیوند|زبانه
fr|Retour|Chargement|Déplacer vers le haut|Déplacer vers le bas|Effacer le texte|Rechercher|Augmenter|Diminuer|Nouveau|Progression|Interrupteur|Curseur|Sélecteur|Mois précédent|Mois suivant|Mois|Année|Heure|Minute|AM ou PM|AM|PM|Afficher le mot de passe|Saisissez un nombre|Saisissez un nombre entier|Saisissez un nombre entre {} et {}|Saisissez un nombre supérieur ou égal à {}|Saisissez un nombre inférieur ou égal à {}|Lien|Onglet
he|אחורה|טוען|הזזה למעלה|הזזה למטה|ניקוי המלל|חיפוש|הגדלה|הקטנה|חדש|התקדמות|מתג|מחוון|בורר|החודש הקודם|החודש הבא|חודש|שנה|שעה|דקה|AM או PM|AM|PM|הצגת הסיסמה|יש להזין מספר|יש להזין מספר שלם|יש להזין מספר מ-{} עד {}|יש להזין מספר שאינו קטן מ-{}|יש להזין מספר שאינו גדול מ-{}|קישור|כרטיסייה
hi|वापस|लोड हो रहा है|ऊपर ले जाएँ|नीचे ले जाएँ|टेक्स्ट साफ़ करें|खोजें|बढ़ाएँ|घटाएँ|नया|प्रगति|स्विच|स्लाइडर|चयनिका|पिछला महीना|अगला महीना|महीना|वर्ष|घंटा|मिनट|AM या PM|AM|PM|पासवर्ड दिखाएँ|कोई संख्या डालें|कोई पूर्ण संख्या डालें|{} से {} तक की संख्या डालें|{} या उससे अधिक की संख्या डालें|{} या उससे कम की संख्या डालें|लिंक|टैब
id|Kembali|Memuat|Pindahkan ke atas|Pindahkan ke bawah|Bersihkan teks|Cari|Tambah|Kurangi|Baru|Kemajuan|Sakelar|Penggeser|Pemilih|Bulan sebelumnya|Bulan berikutnya|Bulan|Tahun|Jam|Menit|AM atau PM|AM|PM|Tampilkan kata sandi|Masukkan angka|Masukkan bilangan bulat|Masukkan angka dari {} sampai {}|Masukkan angka {} atau lebih|Masukkan angka {} atau kurang|Tautan|Tab
it|Indietro|Caricamento|Sposta in alto|Sposta in basso|Cancella testo|Cerca|Aumenta|Diminuisci|Nuovo|Avanzamento|Interruttore|Cursore|Selettore|Mese precedente|Mese successivo|Mese|Anno|Ora|Minuto|AM o PM|AM|PM|Mostra la password|Inserisci un numero|Inserisci un numero intero|Inserisci un numero da {} a {}|Inserisci un numero maggiore o uguale a {}|Inserisci un numero minore o uguale a {}|Link|Scheda
ja|戻る|読み込み中|上に移動|下に移動|テキストを消去|検索|増やす|減らす|新着|進行状況|スイッチ|スライダー|ピッカー|前の月|次の月|月|年|時|分|午前または午後|午前|午後|パスワードを表示|数値を入力してください|整数を入力してください|{}から{}までの数値を入力してください|{}以上の数値を入力してください|{}以下の数値を入力してください|リンク|タブ
ko|뒤로|로드 중|위로 이동|아래로 이동|텍스트 지우기|검색|증가|감소|새 항목|진행 상태|스위치|슬라이더|선택기|이전 달|다음 달|월|연도|시|분|오전 또는 오후|오전|오후|암호 보기|숫자를 입력하세요|정수를 입력하세요|{}부터 {}까지의 숫자를 입력하세요|{} 이상의 숫자를 입력하세요|{} 이하의 숫자를 입력하세요|링크|탭
nl|Terug|Laden|Omhoog verplaatsen|Omlaag verplaatsen|Tekst wissen|Zoeken|Verhogen|Verlagen|Nieuw|Voortgang|Schakelaar|Schuifknop|Kiezer|Vorige maand|Volgende maand|Maand|Jaar|Uur|Minuut|AM of PM|AM|PM|Toon wachtwoord|Voer een getal in|Voer een geheel getal in|Voer een getal van {} tot en met {} in|Voer een getal van {} of meer in|Voer een getal van {} of minder in|Link|Tabblad
pl|Wstecz|Wczytywanie|Przesuń w górę|Przesuń w dół|Wymaż tekst|Szukaj|Zwiększ|Zmniejsz|Nowe|Postęp|Przełącznik|Suwak|Wybór|Poprzedni miesiąc|Następny miesiąc|Miesiąc|Rok|Godzina|Minuta|AM lub PM|AM|PM|Pokaż hasło|Wpisz liczbę|Wpisz liczbę całkowitą|Wpisz liczbę od {} do {}|Wpisz liczbę nie mniejszą niż {}|Wpisz liczbę nie większą niż {}|Link|Karta
pt|Voltar|Carregando|Mover para cima|Mover para baixo|Limpar texto|Buscar|Aumentar|Diminuir|Novo|Progresso|Interruptor|Controle deslizante|Seletor|Mês anterior|Próximo mês|Mês|Ano|Hora|Minuto|AM ou PM|AM|PM|Mostrar senha|Digite um número|Digite um número inteiro|Digite um número de {} a {}|Digite um número a partir de {}|Digite um número até {}|Link|Guia
pt-PT|Voltar|A carregar|Mover para cima|Mover para baixo|Limpar texto|Pesquisar|Aumentar|Diminuir|Novo|Progresso|Interruptor|Nivelador|Seletor|Mês anterior|Mês seguinte|Mês|Ano|Hora|Minuto|AM ou PM|AM|PM|Mostrar palavra-passe|Introduza um número|Introduza um número inteiro|Introduza um número de {} a {}|Introduza um número a partir de {}|Introduza um número até {}|Ligação|Separador
ru|Назад|Загрузка|Переместить вверх|Переместить вниз|Очистить текст|Поиск|Увеличить|Уменьшить|Новое|Выполнение|Переключатель|Ползунок|Выбор|Предыдущий месяц|Следующий месяц|Месяц|Год|Час|Минута|AM или PM|AM|PM|Показать пароль|Введите число|Введите целое число|Введите число от {} до {}|Введите число не меньше {}|Введите число не больше {}|Ссылка|Вкладка
th|ย้อนกลับ|กำลังโหลด|ย้ายขึ้น|ย้ายลง|ล้างข้อความ|ค้นหา|เพิ่ม|ลด|ใหม่|ความคืบหน้า|สวิตช์|แถบเลื่อน|ตัวเลือก|เดือนก่อน|เดือนถัดไป|เดือน|ปี|ชั่วโมง|นาที|AM หรือ PM|AM|PM|แสดงรหัสผ่าน|ป้อนตัวเลข|ป้อนจำนวนเต็ม|ป้อนตัวเลขตั้งแต่ {} ถึง {}|ป้อนตัวเลขตั้งแต่ {} ขึ้นไป|ป้อนตัวเลขไม่เกิน {}|ลิงก์|แท็บ
tr|Geri|Yükleniyor|Yukarıya taşı|Aşağıya taşı|Metni sil|Ara|Artır|Azalt|Yeni|İlerleme|Anahtar|Sürgü|Seçici|Önceki ay|Sonraki ay|Ay|Yıl|Saat|Dakika|ÖÖ veya ÖS|ÖÖ|ÖS|Parolayı göster|Bir sayı girin|Bir tam sayı girin|{} ile {} arasında bir sayı girin|{} veya daha büyük bir sayı girin|{} veya daha küçük bir sayı girin|Bağlantı|Sekme
uk|Назад|Завантаження|Перемістити вгору|Перемістити вниз|Очистити текст|Пошук|Збільшити|Зменшити|Нове|Перебіг|Перемикач|Повзунок|Селектор|Попередній місяць|Наступний місяць|Місяць|Рік|Година|Хвилина|дп або пп|дп|пп|Показати пароль|Введіть число|Введіть ціле число|Введіть число від {} до {}|Введіть число не менше {}|Введіть число не більше {}|Посилання|Вкладка
ur|واپس|لوڈ ہو رہا ہے|اوپر لے جائیں|نیچے لے جائیں|متن صاف کریں|تلاش کریں|بڑھائیں|کم کریں|نیا|پیش رفت|سوئچ|سلائیڈر|منتخب کنندہ|پچھلا مہینہ|اگلا مہینہ|مہینہ|سال|گھنٹہ|منٹ|AM یا PM|AM|PM|پاس ورڈ دکھائیں|ایک نمبر درج کریں|ایک مکمل عدد درج کریں|{} سے {} تک کا نمبر درج کریں|{} یا اس سے زیادہ کا نمبر درج کریں|{} یا اس سے کم کا نمبر درج کریں|لنک|ٹیب
vi|Quay lại|Đang tải|Di chuyển lên|Di chuyển xuống|Xóa văn bản|Tìm kiếm|Tăng|Giảm|Mới|Tiến trình|Công tắc|Thanh trượt|Bộ chọn|Tháng trước|Tháng sau|Tháng|Năm|Giờ|Phút|SA hoặc CH|SA|CH|Hiển thị mật khẩu|Nhập một số|Nhập một số nguyên|Nhập một số từ {} đến {}|Nhập một số từ {} trở lên|Nhập một số từ {} trở xuống|Liên kết|Thẻ
zh|返回|正在加载|上移|下移|清除文本|搜索|增加|减少|新内容|进度|开关|滑块|选择器|上个月|下个月|月|年|时|分|上午或下午|上午|下午|显示密码|请输入数字|请输入整数|请输入 {} 到 {} 之间的数字|请输入不小于 {} 的数字|请输入不大于 {} 的数字|链接|标签页
zh-Hant|返回|載入中|向上移動|向下移動|清除文字|搜尋|增加|減少|新內容|進度|開關|滑桿|選擇器|上個月|下個月|月|年|時|分|上午或下午|上午|下午|顯示密碼|請輸入數字|請輸入整數|請輸入 {} 到 {} 之間的數字|請輸入不小於 {} 的數字|請輸入不大於 {} 的數字|連結|標籤頁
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
            let words = words_of_user(TABLE);
            OF_USER.set(Some(words));
            words
        });
        self.of(words)
    }

    /// Returns it with these values in the places of its `{}`, one after the other.
    pub fn with(self, values: &[&str]) -> String {
        let mut parts = self.text().split("{}");
        let mut text = parts.next().unwrap_or_default().to_owned();
        for (value, part) in values.iter().zip(parts) {
            text.push_str(value);
            text.push_str(part);
        }
        text
    }

    fn of(self, words: &'static str) -> &'static str {
        words.split('|').nth(self as usize).unwrap_or_default()
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&OF_USER, None);
}

pub(crate) fn forget_language() {
    OF_USER.set(None);
}

/// Returns the line of the language of the user in a table such as the one of `Phrase`.
#[doc(hidden)]
pub fn words_of_user(table: &'static str) -> &'static str {
    words_in(table, &locale().tag)
}

fn words_in<'a>(table: &'a str, tag: &str) -> &'a str {
    let line_of = |language: &str| {
        let mut lines = table.lines();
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
pub(crate) mod tests {
    use super::*;

    pub(crate) fn languages() -> impl Iterator<Item = &'static str> {
        TABLE.lines().filter_map(|line| line.split('|').next())
    }

    #[test]
    fn every_language_has_every_phrase() {
        let count = Phrase::Tab as usize + 1;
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
            assert_eq!(Phrase::Search.of(words_in(TABLE, tag)), word, "{tag}");
        }
    }

    #[test]
    fn a_phrase_has_a_place_for_each_value_in_every_language() {
        let places = |phrase: Phrase, words| phrase.of(words).matches("{}").count();
        for line in TABLE.lines() {
            let (tag, words) = line.split_once('|').expect("a language and its words");
            assert_eq!(places(Phrase::EnterWholeNumber, words), 0, "{tag}");
            assert_eq!(places(Phrase::EnterNumberFromTo, words), 2, "{tag}");
            assert_eq!(places(Phrase::EnterNumberFrom, words), 1, "{tag}");
            assert_eq!(places(Phrase::EnterNumberUpTo, words), 1, "{tag}");
        }
        let words = Phrase::EnterNumberFromTo.with(&["1", "300"]);
        assert_eq!(words, "Enter a number from 1 to 300");
    }

    #[test]
    fn a_language_that_is_not_here_gets_english() {
        for tag in ["fil-PH", "e", "enm", "", "-"] {
            assert_eq!(Phrase::Back.of(words_in(TABLE, tag)), "Back", "{tag:?}");
        }
    }
}
