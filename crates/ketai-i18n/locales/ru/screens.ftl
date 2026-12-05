# Screens and popups (ui.rs)

## Shared

track-count = { $count ->
    [one] { $count } песня
    [few] { $count } песни
   *[many] { $count } песен
}
duration-minutes = { $minutes } мин
duration-hours-minutes = { $hours } ч { $minutes } мин
section-songs = ПЕСНИ
section-playlists = ПЛЕЙЛИСТЫ
playlists-none = Нет плейлистов
now-nothing = Ничего не играет
now-playing-heading = СЕЙЧАС ИГРАЕТ

## Add to playlist popup

add-title = Добавить в плейлист
add-again-title = Добавить ещё раз?
add-already-in = Эта песня уже есть в «{ $name }».
add-anyway = всё равно добавить
add-skip = не добавлять
add-hints = ⏎ добавить · x убрать · c новый · esc закрыть

## Devices popup

devices-title = Подключиться к устройству
devices-none = нет
devices-current = ТЕКУЩЕЕ УСТРОЙСТВО
devices-other = ДРУГИЕ УСТРОЙСТВА
devices-follows-default = как по умолчанию: { $name }
devices-no-server = Нет доступного звукового сервера
devices-hints = ⏎ подключить · ↑↓ выбрать · esc закрыть

## Folders popup

folders-title = Папки библиотеки
folders-empty = Папок пока нет. Добавьте папку клавишей a.
folders-add-label = Добавить:
folders-remove-confirm = Убрать { $path } и её песни из индекса?  y подтвердить · esc отмена
folders-scanning = Сканирование… { $done } / { $total }
folders-hints-input = ⏎ добавить · esc отмена · ~ это домашняя папка
folders-hints = a добавить · x убрать · s сканировать эту · S сканировать все · esc закрыть

## Quick search

palette-actions = ДЕЙСТВИЯ
palette-song-hints = ⏎ играть  ⇥ в очередь
palette-hints = ↑↓ выбрать · ⏎ выполнить · esc закрыть

## Now playing and queue

now-pick-something = Выберите что-нибудь в Библиотеке (3) или Поиске (4)
now-favorite = Избранное
now-add-to-playlist = В плейлист
now-up-next = ДАЛЕЕ
queue-heading = ОЧЕРЕДЬ
queue-shuffle = случайный порядок
queue-repeat = повтор после окончания

## Lyrics

lyrics-translation = Перевод
lyrics-romanized = Транслитерация
lyrics-original = Оригинал
lyrics-off = нет
lyrics-mode-classic = классический
lyrics-mode-karaoke = караоке
lyrics-mode-karaoke-unavailable = караоке (недоступно)
lyrics-layer = Слой
lyrics-offset = Сдвиг
lyrics-mode = Режим
lyrics-loading = Загрузка текста…
lyrics-none = У этой песни нет текста
lyrics-none-hint = Добавьте .lrc, .ttml или .txt с тем же именем, что и аудиофайл

## Library

library-title = Ваша библиотека
library-playlists-chip = Плейлисты
library-no-playlists = Нет плейлистов
library-create-hint = c — создать · g группа · m переместить · i картинка
library-switch-view = h / l — сменить вид
library-unknown = Нет данных
library-all-songs = Все песни
library-hints = ⏎ играть · a в очередь · h/l вид · esc назад
table-title = НАЗВАНИЕ
table-album = АЛЬБОМ
table-year = ГОД
playlist-new-name = Название нового плейлиста
playlist-new-hints = ⏎ создать · esc отмена
playlist-heading = ПЛЕЙЛИСТ
playlist-hints = ⏎ играть · a в очередь · x убрать · esc назад

## Search

search-empty = Начните вводить для поиска в библиотеке
search-empty-hint = Поиск по названию, исполнителю, альбому и имени файла
search-searching = Поиск…
search-no-results-hint = Если вашей музыки нет, просканируйте папку из быстрого поиска (/)
search-best = ЛУЧШИЙ РЕЗУЛЬТАТ
search-song = Песня
search-play = Играть
search-local = В ЛОКАЛЬНОЙ БИБЛИОТЕКЕ

## Service screen and header

header-disconnected = нет связи с ketaid

## Tabs, library views, palette actions and search filters
tab-now-playing = Сейчас играет
tab-lyrics = Текст
tab-library = Библиотека
tab-search = Поиск
view-playlists = Плейлисты
view-songs = Песни
view-artists = Исполнители
view-albums = Альбомы
view-folders = Папки
view-years = Годы
view-genres = Жанры
palette-devices = Сменить аудиовыход…
palette-scan-all = Сканировать всю библиотеку
palette-lyrics-layers = Текст: выбрать слои…
palette-folders = Папки библиотеки…
palette-keys = Показать сочетания клавиш…
palette-rescan-lyrics = Текст: искать снова
filter-all = Все
filter-songs = Песни
filter-playlists = Плейлисты
filter-local-files = Локальные файлы

## Language popup
palette-language = Сменить язык…
notice-language-not-saved = Не удалось сохранить язык: { $error }
language-title = Язык интерфейса
language-auto = Автоматически (система: { $name })
language-hints = ↑↓ выбрать · ⏎ применить · esc закрыть

## Generated lyrics folder
palette-lyrics-dir = Папка текстов…
lyrics-dir-title = Папка сгенерированных текстов
lyrics-dir-using = Используется:
lyrics-dir-none = нет
lyrics-dir-ok = Всё в порядке: сгенерированные тексты сохраняются здесь.
lyrics-dir-hint = Меняется через [lyrics] dir в config.toml; ketai сам переносит файлы.
lyrics-dir-error-not-writable = Нет доступа на запись в { $configured }; используется { $using }
lyrics-dir-error-not-found = Не удалось создать { $configured }; используется { $using }
lyrics-dir-error-no-space = Нет места в { $configured }; используется { $using }
lyrics-dir-error-move-conflict = Некоторые файлы уже были в { $configured } и остались в старой папке
lyrics-dir-error-default-not-writable = Ни в одну папку текстов нельзя записать: транслитерация хранится только в этом сеансе

## Japanese dictionaries
palette-dictionaries = Словари…
dict-title = Словари для транслитерации японского
dict-loading = Загрузка…
dict-status-missing = Не установлен
dict-status-preparing = Подготовка…
dict-status-downloading = Загрузка
dict-status-paused = Загрузка приостановлена
dict-status-resuming = Возобновление…
dict-status-cancelling = Отмена загрузки…
dict-status-downloaded = Скачано (проверено)
dict-status-building = Сборка…
dict-status-unloading = Удаление…
dict-status-installed = Установлен
dict-status-broken = Повреждён: скачайте заново
dict-status-failed = Ошибка
dict-key-select = выбрать
dict-key-install = скачать
dict-key-redownload = скачать заново
dict-key-install-local = установить локальный zip
dict-key-pause = пауза
dict-key-resume = продолжить
dict-key-cancel = отменить
dict-key-remove = удалить
dict-key-close = закрыть
dict-error-network = Соединение потеряно: загрузка приостановлена, нажмите p, чтобы продолжить
dict-error-no-local-zip = В папке словаря нет zip
dict-tradeoff-unidic-2-1-2 = Легче, но менее точный: гораздо меньше загрузка, место и память; хуже читает новые слова и имена.
dict-tradeoff-unidic-3-1-1 = Точнее, но тяжелее: лучше читает кандзи и новые слова; занимает примерно в 3,5 раза больше.
dict-sizes = Загрузка { $download } · Диск { $disk } · ОЗУ при транслитерации { $ram }
dict-manual = Чтобы установить вручную, положите официальный zip в { $dir } и нажмите m.
dict-local-zip = В папке есть zip: нажмите m, чтобы установить его
dict-error-hash-mismatch = Файл не совпадает с официальным (SHA-256); он удалён
dict-error-no-space = Нет места на диске
dict-error-not-writable = Нельзя записать в папку словарей
dict-error-build-failed = Не удалось подготовить словарь из zip
dict-error-load-failed = Словарь не читается
dict-error-outdated = Словарь от другой версии ketai: установите его заново
dict-error-io = Ошибка диска

## Dictionary in use
dict-key-use = использовать
dict-in-use = Используется
notice-dictionary-not-saved = Не удалось сохранить выбор словаря: { $error }

## Dictionaries popup, short trade-offs
dict-short-unidic-2-1-2 = Легче, но менее точный
dict-short-unidic-3-1-1 = Точнее, но тяжелее

## Romanization toggle
lyrics-romanization = Транслитерация
lyrics-yes = да

lyrics-paste-title = Добавить текст
lyrics-paste-empty = Вставьте текст сюда сочетанием вставки вашего терминала (например ctrl+shift+v). TTML, LRC или обычный текст.
lyrics-paste-replace = У этой песни уже есть текст. При сохранении вставленный текст заменит текущий вместе с его транслитерацией и переводами.
lyrics-paste-showing = строки { $from }–{ $to } из { $lines }
lyrics-paste-hints = ⏎ сохранить · ↑↓ прокрутка · ⌫ очистить · esc отмена

# Sincronizar con el telefono
sync-title = Синхронизация с телефоном
sync-empty = Пока нечего выбрать: добавьте папки в библиотеку или создайте плейлист.
sync-folders = Папки
sync-playlists = Плейлисты
sync-phone = Телефон подключён ({ $peer })
sync-waiting = Ожидание телефона… отсканируйте код в ketai
sync-progress = Загружено песен: { $files } ({ $mb } МБ)
sync-port-fallback = Порт 47800 был занят: брандмауэр может заблокировать этот
sync-closed = Нажмите p, чтобы показать код для телефона (та же сеть Wi-Fi). Или ketai sync --usb по кабелю.
sync-too-small = Увеличьте терминал, чтобы увидеть QR-код.
sync-saved = Выбор сохранён
palette-sync = Синхронизация с телефоном…
sync-showing = { $from }–{ $to } из { $total }
sync-from-pc = Этот ПК
sync-to-phone = Телефон
sync-folders-in = Папки в { $dir }
sync-key-space = пробел
sync-key-mark = отметить
sync-key-save = сохранить
sync-key-show-qr = показать QR
sync-key-new-qr = новый QR
sync-key-stop = прекратить доступ
sync-key-close = закрыть
sync-key-close-sharing = закрыть (доступ остаётся)
group-count = { $count ->
    [one] Группа · { $count } элемент
    [few] Группа · { $count } элемента
   *[other] Группа · { $count } элементов
}
group-new-name = Название новой группы
playlist-image-path = Путь к изображению (jpg, png, webp; обрезается до квадрата)
library-moving = перемещение · ⏎ сюда · esc отмена
