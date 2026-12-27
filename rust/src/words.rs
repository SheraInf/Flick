//! Short interface labels have little context for the sentence translator.
//! Only translate exact, isolated terms. Never substitute words in a sentence.
const TERMS: &[(&str, &str)] = &[
    ("open", "открыть"),
    ("close", "закрыть"),
    ("save", "сохранить"),
    ("save as", "сохранить как"),
    ("file", "файл"),
    ("folder", "папка"),
    ("new folder", "новая папка"),
    ("new", "новый"),
    ("edit", "правка"),
    ("view", "вид"),
    ("help", "справка"),
    ("settings", "настройки"),
    ("options", "параметры"),
    ("tools", "инструменты"),
    ("search", "поиск"),
    ("find", "найти"),
    ("replace", "заменить"),
    ("select", "выбрать"),
    ("select all", "выделить всё"),
    ("copy", "копировать"),
    ("paste", "вставить"),
    ("cut", "вырезать"),
    ("delete", "удалить"),
    ("cancel", "отмена"),
    ("undo", "отменить"),
    ("redo", "повторить"),
    ("apply", "применить"),
    ("back", "назад"),
    ("next", "далее"),
    ("start", "пуск"),
    ("home", "главная"),
    ("stop", "стоп"),
    ("play", "воспроизвести"),
    ("pause", "пауза"),
    ("exit", "выход"),
    ("quit", "выйти"),
    ("retry", "повторить попытку"),
    ("refresh", "обновить"),
    ("download", "скачать"),
    ("upload", "загрузить"),
    ("update", "обновление"),
    ("install", "установить"),
    ("uninstall", "удалить программу"),
    ("run", "запустить"),
    ("yes", "да"),
    ("no", "нет"),
    ("on", "вкл"),
    ("off", "выкл"),
    ("ok", "ок"),
    ("done", "готово"),
    ("skip", "пропустить"),
    ("more", "ещё"),
    ("continue", "продолжить"),
    ("enable", "включить"),
    ("disable", "отключить"),
    ("reset", "сбросить"),
    ("share", "поделиться"),
    ("send", "отправить"),
    ("link", "ссылка"),
    ("text", "текст"),
    ("image", "изображение"),
    ("screen", "экран"),
    ("window", "окно"),
    ("tab", "вкладка"),
    ("error", "ошибка"),
    ("warning", "предупреждение"),
    ("password", "пароль"),
    ("sign in", "войти"),
    ("sign out", "выйти из аккаунта"),
    ("account", "аккаунт"),
    ("language", "язык"),
    ("translate", "перевести"),
    ("translation", "перевод"),
    ("hello", "привет"),
    ("hi", "привет"),
    ("world", "мир"),
    ("cat", "кот"),
    ("cat", "кошка"),
    ("dog", "собака"),
    ("house", "дом"),
    ("thanks", "спасибо"),
    ("please", "пожалуйста"),
    ("good", "хорошо"),
    ("morning", "утро"),
    ("goodbye", "до свидания"),
];

pub fn lookup(text: &str, to_ru: bool) -> Option<String> {
    let word = text.trim();
    if word.len() > 64 {
        return None;
    }
    let key = word.to_lowercase();
    let value = TERMS.iter().find_map(|&(en, ru)| {
        let (src, dst) = if to_ru { (en, ru) } else { (ru, en) };
        (src == key).then_some(dst)
    })?;
    if word.chars().next()?.is_uppercase() {
        let mut chars = value.chars();
        return Some(chars.next()?.to_uppercase().chain(chars).collect());
    }
    Some(value.into())
}

#[test]
fn isolated_labels_only() {
    assert_eq!(lookup(" File ", true).as_deref(), Some("Файл"));
    assert_eq!(lookup("Кот", false).as_deref(), Some("Cat"));
    assert!(lookup("Open the file", true).is_none());
    assert!(lookup("Открыть", true).is_none());
}
