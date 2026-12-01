# Actions, keys, service and status messages

## Описания действий [keys] (без префикса вида)

action-toggle = Воспроизвести или пауза
action-next = Следующий
action-previous = Предыдущий
action-seek-forward = Вперёд на 5 с
action-seek-back = Назад на 5 с
action-volume-up = Громче
action-volume-down = Тише
action-mute = Без звука
action-shuffle = Перемешать
action-repeat = Повтор
action-devices = Аудиовыход
action-folders = Папки библиотеки
action-sync = Синхронизация с телефоном
action-favorite = Добавить в избранное
action-add-to-playlist = Добавить в плейлист
action-actions = Действия и быстрый поиск
action-quit = Выход
action-next-tab = Следующая вкладка
action-prev-tab = Предыдущая вкладка
action-tab-now-playing = Перейти в «Сейчас играет»
action-tab-lyrics = Перейти в «Текст»
action-tab-library = Перейти в «Библиотеку»
action-tab-search = Перейти в «Поиск»
action-lyrics-layer = сменить основной слой
action-lyrics-translation = показать или скрыть перевод
action-lyrics-offset-down = смещение -50 мс
action-lyrics-offset-up = смещение +50 мс
action-lyrics-mode = классический режим или караоке
action-lyrics-estimate = оценить тайминг по словам
action-queue-move-up = поднять выбранную песню
action-queue-move-down = опустить выбранную песню
action-queue-remove = убрать выбранную песню
action-queue-add-to-playlist = добавить выбранную песню в плейлист
# Описание с видом, где действует, вне сгруппированного списка.
action-in-lyrics = Текст: { $action }
action-in-queue = Очередь: { $action }

## Список сочетаний и повторяющиеся клавиши

keys-title = Сочетания клавиш
keys-group-global = Во всех видах
keys-group-lyrics = В «Тексте»
keys-group-queue = В «Сейчас играет» (очередь)
keys-none = без клавиши
keys-footer = Ctrl+C всегда выходит. Меняются в [keys] файла config.toml.
keys-scroll = { $at }/{ $total }   ↑ ↓ прокрутка{"   "}
keys-close = esc закрыть
keys-quit = q выход
keys-space = Пробел
keys-dup-title = Повторяющиеся клавиши в config.toml
keys-dup-rule = Каждая клавиша должна принадлежать одному действию.
keys-dup-fix = Исправьте [keys] и сохраните: ketai разблокируется сам.
keys-dup-count = в { $count ->
    [one] { $count } действии
    [few] { $count } действиях
    [many] { $count } действиях
   *[other] { $count } действиях
}

## Экран службы

service-binary-at = бинарник: { $path }
service-binary-missing = бинарник ketaid не найден
service-connected = Подключено к ketaid
service-starting = Запуск ketaid…
service-starting-detail = Юнит активен; ждём ответа
service-starting-hints = автоматический повтор · q выход
service-not-running = Служба ketaid не запущена
service-stopped-detail = Юнит ketaid.socket установлен, но неактивен{ $enabled ->
    [yes] {" "}(включён)
   *[no] {""}
} · { $binary }
service-stopped-hints = ⏎ запустить · e включить · r повторить · q выход
service-not-installed = Служба ketaid не установлена
service-not-installed-detail = Нет юнитов systemd для ketaid · { $binary }
service-not-installed-hints = ⏎ установить и запустить · r повторить · q выход
service-unresponsive = ketaid не отвечает
service-unresponsive-detail = Процесс { $pid } не отвечает на управляющем сокете
service-unresponsive-hints = ⏎ перезапустить · r повторить · q выход
service-no-systemd-detail = Нет пользовательского systemd: запуск в ручном режиме · { $binary }
service-no-systemd-hints = ⏎ запустить · r повторить · q выход
service-button-start = Запустить службу
service-button-enable = Всегда запускать с сеансом
service-button-install = Установить и запустить
service-button-restart = Перезапустить
service-working = выполняется…
service-confirm-restart = Перезапустить процесс { $pid }?  y подтвердить · esc отмена
service-error-no-binary = бинарник ketaid не найден
service-error-launch = не удалось запустить ketaid: { $error }
service-error-setsid = setsid завершился с { $status }
service-error-no-bus = нет сеансовой шины D-Bus
service-error-no-home = HOME не задан

## Уведомления

notice-needs-kitty = ketai нужен терминал с графическим протоколом kitty (kitty, Ghostty, WezTerm, Konsole или herdr внутри одного из них).
    Чтобы использовать без обложек: KETAI_NO_IMAGES=1 ketai
notice-mode-not-saved = Не удалось сохранить режим в config.toml: { $error }
notice-invalid-name = Недопустимое имя: оно не может быть пустым, начинаться с . или содержать /
notice-playlist-exists = «{ $name }» уже существует
notice-playlist-created = Плейлист «{ $name }» создан
notice-cannot-remove-current = Эта песня играет: перейдите к следующей, чтобы её сменить
notice-removed-from = Удалено из «{ $name }»
notice-remove-failed = Не удалось удалить: { $error }
notice-added-to = Добавлено в «{ $name }»
notice-add-failed = Не удалось добавить: { $error }

## Аудиовыход

app-output-default = По умолчанию
app-output-none = Нет устройства
app-output-system-default = Системный по умолчанию

## config.toml errors and warnings
config-syntax = { $detail }
config-not-a-section = { $section }: должен быть разделом [{ $section }]
config-not-bool = { $key }: должно быть true или false
config-not-color-text = { $key }: должно быть строкой вида "#rrggbb"
config-bad-color-or-cover = { $key }: неверный цвет "{ $value }" (используйте "#rrggbb" или "cover")
config-bad-color = { $key }: неверный цвет "{ $value }" (используйте "#rrggbb")
config-unknown-key = { $key }: неизвестный ключ, пропущен
config-unknown-action = { $key }: неизвестное действие, пропущено
config-key-list-not-text = { $key }: список должен состоять из строк
config-not-key = { $key }: должна быть клавиша вида "ctrl+p" или список
config-bad-key = { $key }: неверная клавиша "{ $value }"
config-lyrics-mode = { $key }: должно быть "classic" или "karaoke"
config-lyrics-size = { $key }: должно быть число от { $min } до { $max } (строк)
config-not-lines = { $key }: должно быть число (строк)
config-not-font = { $key }: должен быть путь к файлу шрифта
config-bad-language = { $key }: неверный язык { $value } (используйте { $valid })
config-unknown-section = { $section }: неизвестный раздел, пропущен
config-key-conflict = keys: { $key } назначена и на { $first }, и на { $second }
config-read-failed = не удалось прочитать: { $error }
config-no-folder = путь без папки
config-mkdir-failed = не удалось создать папку: { $error }
config-write-failed = не удалось записать: { $error }
config-save-failed = не удалось сохранить: { $error }

action-add-lyrics = добавить текст (вставкой)
action-in-player = Текст и «Сейчас играет»: { $action }
keys-group-player = В «Тексте» и «Сейчас играет»
notice-lyrics-saved = Текст сохранён
notice-lyrics-not-saved = Не удалось сохранить текст: { $error }
