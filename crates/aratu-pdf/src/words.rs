//! What a screen reader calls a page, in the language of the user.

use aratu_ui::words_of_user;

const TABLE: &str = "\
en|Page {} of {}
ar|الصفحة {} من {}
de|Seite {} von {}
es|Página {} de {}
fa|صفحه {} از {}
fr|Page {} sur {}
he|עמוד {} מתוך {}
hi|{} में से पेज {}
id|Halaman {} dari {}
it|Pagina {} di {}
ja|{}/{} ページ
ko|{}/{} 페이지
nl|Pagina {} van {}
pl|Strona {} z {}
pt|Página {} de {}
pt-PT|Página {} de {}
ru|Страница {} из {}
th|หน้า {} จาก {}
tr|Sayfa {}/{}
uk|Сторінка {} з {}
ur|صفحہ {} از {}
vi|Trang {}/{}
zh|第 {} 页，共 {} 页
zh-Hant|第 {} 頁，共 {} 頁";

pub(crate) fn page_of(page: usize, count: usize) -> String {
    let words = words_of_user(TABLE);
    let words = words.replacen("{}", &page.to_string(), 1);
    words.replacen("{}", &count.to_string(), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_has_words_in_every_language() {
        assert_eq!(TABLE.lines().count(), 24);
        assert!(TABLE.lines().all(|line| line.matches("{}").count() == 2));
        assert_eq!(page_of(3, 12), "Page 3 of 12");
    }
}
