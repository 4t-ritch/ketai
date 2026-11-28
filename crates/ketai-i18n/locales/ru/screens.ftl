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
library-create-hint = c — создать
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

service-binary-at = бинарник: { $path }
service-binary-missing = бинарник ketaid не найден
service-connected = Подключено к ketaid
service-starting = Запуск ketaid…
service-starting-sub = Юнит активен; ждём ответа
service-retrying-hints = автоматический повтор · q выход
service-not-running = Служба ketaid не запущена
service-stopped-sub = Юнит ketaid.socket установлен, но не активен
service-enabled = включён
service-start = Запустить службу
service-start-always = Всегда запускать вместе с сеансом
service-stopped-hints = ⏎ запустить · e включить · r повторить · q выход
service-not-installed = Служба ketaid не установлена
service-no-units = Нет юнитов systemd для ketaid
service-install = Установить и запустить
service-install-hints = ⏎ установить и запустить · r повторить · q выход
service-unresponsive = ketaid не отвечает
service-unresponsive-sub = Процесс { $pid } не отвечает через управляющий сокет
service-restart = Перезапустить
service-restart-hints = ⏎ перезапустить · r повторить · q выход
service-no-systemd-sub = Нет пользовательского systemd: запуск в ручном режиме
service-start-hints = ⏎ запустить · r повторить · q выход
service-working = выполняется…
service-restart-confirm = Перезапустить процесс { $pid }?  y подтвердить · esc отмена
header-disconnected = нет связи с ketaid
